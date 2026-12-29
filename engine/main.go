// engine: the hub's CI actions engine (v1).
//
//	:8082 runner API: Forgejo runner protocol (/api/actions/...), the action
//	      proxy (/_actions/...), and the trigger intake (/api/internal/trigger)
//	      called by hub-ci-adapter.
//	:8081 job API: checkout (git smart-HTTP from Radicle storage, job token),
//	      artifacts v4 (Twirp JSON + signed blob URLs), log readout.
//
// v1 trust policy (spec/ci/ci-security.md): a push on a canonical branch runs
// automatically (only delegates can update those, enforced by radicle-node); a
// patch runs only if its author is a delegate of the repo. No approval queue.
// Runs and logs are recorded under HUB_DATA (shared with the hub, which
// serves them read-only in the web UI/API).
package main

import (
	"bytes"
	"context"
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"encoding/xml"
	"errors"
	"fmt"
	"io"
	"log"
	"net/http"
	"net/http/cgi"
	"os"
	"os/exec"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"

	runnerv1 "code.forgejo.org/forgejo/actions-proto/runner/v1"
	"code.forgejo.org/forgejo/actions-proto/runner/v1/runnerv1connect"
	"connectrpc.com/connect"
	"github.com/golang-jwt/jwt/v5"
	"google.golang.org/protobuf/types/known/structpb"
	"gopkg.in/yaml.v3"
)

var (
	radHome    = env("RAD_HOME", "/radicle")
	dataDir    = env("HUB_DATA", "/data")
	configRID  = env("HUB_CONFIG_RID", "")
	publicURL  = env("HUB_PUBLIC_URL", "http://job-gateway")
	listenRnr  = env("HUB_RUNNER_LISTEN", "0.0.0.0:8082")
	listenJob  = env("HUB_JOB_LISTEN", "0.0.0.0:8081")
	allowOwn   = env("HUB_ACTIONS_ALLOW", "actions,docker")
	upstream   = env("HUB_ACTIONS_UPSTREAM", "https://code.forgejo.org")
	runnerUUID = env("RUNNER_UUID", "")
	runnerTok  = env("RUNNER_TOKEN", "")

	// stock artifact actions refuse non-GitHub hosts; serve Forgejo's forks
	substitutes = map[string]string{
		"actions/upload-artifact":   "https://code.forgejo.org/forgejo/upload-artifact",
		"actions/download-artifact": "https://code.forgejo.org/forgejo/download-artifact",
	}
	jwtKey = randBytes(32)
	urlKey = randBytes(32)
)

func env(k, d string) string {
	if v := os.Getenv(k); v != "" {
		return v
	}
	return d
}

func randBytes(n int) []byte {
	b := make([]byte, n)
	if _, err := rand.Read(b); err != nil {
		panic(err)
	}
	return b
}

// ---------------------------------------------------------------- model

type run struct {
	ID      int64  `json:"id"`
	Repo    string `json:"repo"` // alias
	RID     string `json:"rid"`
	Trigger string `json:"trigger"` // push | patch
	Sha     string `json:"sha"`
	Ref     string `json:"ref"`
	Status  string `json:"status"` // queued | running | success | failure
	Jobs    []*job `json:"jobs"`
}

type job struct {
	ID       int64           `json:"id"`
	RunID    int64           `json:"run_id"`
	Name     string          `json:"name"`
	Workflow string          `json:"workflow"` // file path in the repo
	Token    string          `json:"-"`        // job token (checkout)
	Result   runnerv1.Result `json:"-"`
	Status   string          `json:"status"`
	logs     []string        `json:"-"`
	done     bool            `json:"-"`
}

type engine struct {
	runnerv1connect.UnimplementedRunnerServiceHandler
	mu     sync.Mutex
	runs   []*run
	nextID int64
	queue  []*job // pending jobs
	arts   *artifacts
}

func (e *engine) addRun(r *run) {
	e.runs = append(e.runs, r)
	e.queue = append(e.queue, r.Jobs...)
	e.persist()
}

func (e *engine) persist() {
	// best-effort: runs.json in the shared hub-data volume (hub reads it)
	out := struct {
		Runs []map[string]any `json:"runs"`
	}{}
	for _, r := range e.runs {
		jobs := []map[string]any{}
		for _, j := range r.Jobs {
			jobs = append(jobs, map[string]any{
				"id": j.ID, "run_id": j.RunID, "name": j.Name, "workflow": j.Workflow, "status": j.Status,
			})
		}
		out.Runs = append(out.Runs, map[string]any{
			"id": r.ID, "repo": r.Repo, "rid": r.RID, "trigger": r.Trigger,
			"sha": r.Sha, "ref": r.Ref, "status": r.Status, "jobs": jobs,
		})
	}
	b, _ := json.MarshalIndent(out, "", "  ")
	os.MkdirAll(dataDir, 0o755)
	os.WriteFile(filepath.Join(dataDir, "runs.json"), b, 0o644)
}

// ---------------------------------------------------------------- config / git helpers

func gitRepo(rid string) string {
	return filepath.Join(radHome, "storage", strings.TrimPrefix(rid, "rad:"))
}

func gitOut(dir string, args ...string) (string, error) {
	cmd := exec.Command("git", append([]string{"--git-dir", dir}, args...)...)
	out, err := cmd.Output()
	return string(out), err
}

// aliasFor maps a RID to its hub.yaml alias by reading the config repo.
func aliasFor(rid string) string {
	if configRID == "" {
		return rid
	}
	dir := gitRepo(configRID)
	y, err := gitOut(dir, "cat-file", "-p", "HEAD:hub.yaml")
	if err != nil {
		return rid
	}
	var cfg struct {
		Repos []struct {
			Alias string `yaml:"alias"`
			RID   string `yaml:"rid"`
		} `yaml:"repos"`
	}
	if yaml.Unmarshal([]byte(y), &cfg) != nil {
		return rid
	}
	for _, r := range cfg.Repos {
		if r.RID == rid {
			return r.Alias
		}
	}
	return rid
}

func delegates(rid string) []string {
	cmd := exec.Command("rad", "inspect", "--delegates", rid)
	cmd.Env = append(os.Environ(), "RAD_HOME="+radHome, "RAD_PASSPHRASE=")
	out, err := cmd.Output()
	if err != nil {
		return nil
	}
	var ds []string
	for _, line := range strings.Split(string(out), "\n") {
		f := strings.Fields(line)
		if len(f) > 0 && strings.HasPrefix(f[0], "did:key:") {
			ds = append(ds, strings.TrimPrefix(f[0], "did:key:"))
		}
	}
	return ds
}

// workflowsAt lists .github/workflows/*.yml at a commit.
func workflowsAt(rid, sha string) ([]string, error) {
	dir := gitRepo(rid)
	out, err := gitOut(dir, "ls-tree", "-r", "--name-only", sha, "--", ".github/workflows", ".forgejo/workflows", ".radicle-hub/workflows")
	if err != nil {
		return nil, err
	}
	var files []string
	for _, f := range strings.Split(strings.TrimSpace(out), "\n") {
		if strings.HasSuffix(f, ".yml") || strings.HasSuffix(f, ".yaml") {
			files = append(files, f)
		}
	}
	sort.Strings(files)
	return files, nil
}

// ---------------------------------------------------------------- trigger intake

type triggerReq struct {
	EventType string   `json:"event_type"` // push | patch
	RID       string   `json:"rid"`
	Pusher    string   `json:"pusher"`
	Author    string   `json:"author"`
	Branch    string   `json:"branch"`
	Commits   []string `json:"commits"`
	// patch fields
	Action string `json:"action"`
	Head   string `json:"head"`
	Target string `json:"target"`
}

func (e *engine) handleTrigger(w http.ResponseWriter, r *http.Request) {
	var t triggerReq
	if err := json.NewDecoder(r.Body).Decode(&t); err != nil {
		http.Error(w, err.Error(), 400)
		return
	}
	e.mu.Lock()
	e.nextID++
	runID := e.nextID
	e.mu.Unlock()

	alias := aliasFor(t.RID)
	sha := ""
	ref := ""
	switch t.EventType {
	case "push":
		if len(t.Commits) > 0 {
			sha = t.Commits[len(t.Commits)-1]
		}
		ref = "refs/heads/" + t.Branch
	case "patch":
		// v1 trust policy: patch author must be a repo delegate
		author := strings.TrimPrefix(t.Author, "did:key:")
		ok := false
		for _, d := range delegates(t.RID) {
			if d == author {
				ok = true
			}
		}
		if !ok {
			log.Printf("trigger: patch by non-delegate %s on %s — no run (v1 policy)", author, alias)
			json.NewEncoder(w).Encode(map[string]any{"accepted": false, "reason": "patch author is not a delegate"})
			return
		}
		sha = t.Head
		ref = "refs/pull/" + t.Target
	default:
		http.Error(w, "unsupported event_type", 400)
		return
	}
	if sha == "" {
		http.Error(w, "no commit", 400)
		return
	}
	files, err := workflowsAt(t.RID, sha)
	if err != nil || len(files) == 0 {
		log.Printf("trigger: no workflows at %s:%s (%v) — no run", alias, sha, err)
		json.NewEncoder(w).Encode(map[string]any{"accepted": false, "reason": "no workflows"})
		return
	}

	rn := &run{ID: runID, Repo: alias, RID: t.RID, Trigger: t.EventType, Sha: sha, Ref: ref, Status: "queued"}
	for i, f := range files {
		rn.Jobs = append(rn.Jobs, &job{
			ID: int64(runID)*1000 + int64(i) + 1, RunID: runID,
			Name: strings.TrimSuffix(filepath.Base(f), filepath.Ext(f)),
			Workflow: f, Token: hex.EncodeToString(randBytes(16)), Status: "queued",
		})
	}
	e.mu.Lock()
	e.addRun(rn)
	e.mu.Unlock()
	log.Printf("trigger: run %d on %s@%s (%s, %d jobs)", runID, alias, sha[:8], t.EventType, len(rn.Jobs))
	json.NewEncoder(w).Encode(map[string]any{"accepted": true, "run_id": runID, "info_url": "/" + alias + "/actions/" + strconv.FormatInt(runID, 10)})
}

// ---------------------------------------------------------------- runner API

func auth(h http.Header) error {
	if h.Get("x-runner-uuid") != runnerUUID || h.Get("x-runner-token") != runnerTok {
		return connect.NewError(connect.CodeUnauthenticated, errors.New("bad runner credentials"))
	}
	return nil
}

func (e *engine) Declare(_ context.Context, req *connect.Request[runnerv1.DeclareRequest]) (*connect.Response[runnerv1.DeclareResponse], error) {
	if err := auth(req.Header()); err != nil {
		return nil, err
	}
	log.Printf("Declare: version=%s labels=%v", req.Msg.Version, req.Msg.Labels)
	return connect.NewResponse(&runnerv1.DeclareResponse{Runner: &runnerv1.Runner{
		Id: 1, Uuid: runnerUUID, Name: "local", Version: req.Msg.Version, Labels: req.Msg.Labels,
	}}), nil
}

func runtimeToken(runID, jobID int64) string {
	t := jwt.NewWithClaims(jwt.SigningMethodHS256, jwt.MapClaims{
		"scp": fmt.Sprintf("Actions.Results:%d:%d", runID, jobID),
		"exp": time.Now().Add(2 * time.Hour).Unix(),
		"nbf": time.Now().Add(-time.Minute).Unix(),
	})
	s, _ := t.SignedString(jwtKey)
	return s
}

func (e *engine) findRun(id int64) *run {
	for _, r := range e.runs {
		if r.ID == id {
			return r
		}
	}
	return nil
}

func (e *engine) FetchTask(_ context.Context, req *connect.Request[runnerv1.FetchTaskRequest]) (*connect.Response[runnerv1.FetchTaskResponse], error) {
	if err := auth(req.Header()); err != nil {
		return nil, err
	}
	e.mu.Lock()
	defer e.mu.Unlock()
	if len(e.queue) == 0 {
		return connect.NewResponse(&runnerv1.FetchTaskResponse{TasksVersion: int64(len(e.runs)) + 1}), nil
	}
	j := e.queue[0]
	e.queue = e.queue[1:]
	rn := e.findRun(j.RunID)
	j.Status = "running"
	if rn != nil {
		rn.Status = "running"
	}
	payload, err := gitOut(gitRepo(rn.RID), "show", rn.Sha+":"+j.Workflow)
	if err != nil {
		log.Printf("FetchTask: workflow read failed: %v", err)
		j.Status = "failure"
		j.done = true
		return connect.NewResponse(&runnerv1.FetchTaskResponse{TasksVersion: int64(len(e.runs)) + 1}), nil
	}
	rt := runtimeToken(j.RunID, j.ID)
	// v1 secrets (phase 6): decrypted by the hub into HUB_DATA/secrets.json
	secrets := map[string]string{}
	if b, err := os.ReadFile(filepath.Join(dataDir, "secrets.json")); err == nil {
		var all map[string]map[string]string
		if json.Unmarshal(b, &all) == nil {
			for k, v := range all["*"] {
				secrets[k] = v
			}
			for k, v := range all[rn.Repo] {
				secrets[k] = v
			}
		}
	}
	// phase 7: per-job push token for the hub's /v2/* registry (alias-bound HMAC)
	if b, err := os.ReadFile(filepath.Join(dataDir, "registry-secret")); err == nil {
		m := hmac.New(sha256.New, bytes.TrimSpace(b))
		m.Write([]byte("ci-push:"))
		m.Write([]byte(rn.Repo))
		secrets["HUB_REGISTRY_TOKEN"] = hex.EncodeToString(m.Sum(nil))
	}
	ctx, err := structpb.NewStruct(map[string]any{
		"event":      map[string]any{"ref": rn.Ref},
		"event_name": rn.Trigger,
		"repository": rn.Repo, "repository_owner": strings.SplitN(rn.Repo, "/", 2)[0],
		"sha": rn.Sha, "ref": rn.Ref, "ref_name": strings.TrimPrefix(rn.Ref, "refs/heads/"),
		"ref_type": "branch",
		"server_url":                  publicURL,
		"api_url":                     publicURL + "/api/v1",
		"token":                       j.Token,
		"run_id":                      strconv.FormatInt(j.RunID, 10),
		"run_number":                  strconv.FormatInt(j.RunID, 10),
		"run_attempt":                 "1",
		"job":                         j.Name,
		"workflow":                    j.Name,
		"actor":                       "",
		"forgejo_default_actions_url": publicURL + "/_actions",
		"gitea_default_actions_url":   publicURL + "/_actions",
		"forgejo_runtime_token":       rt,
		"gitea_runtime_token":         rt,
	})
	if err != nil {
		return nil, err
	}
	log.Printf("FetchTask: run %d job %s (%s)", j.RunID, j.Name, j.Workflow)
	return connect.NewResponse(&runnerv1.FetchTaskResponse{
		TasksVersion: int64(len(e.runs)) + 1,
		Task: &runnerv1.Task{
			Id: j.ID, WorkflowPayload: []byte(payload), Context: ctx,
			Secrets: secrets,
		},
	}), nil
}

func (e *engine) jobByID(id int64) *job {
	for _, r := range e.runs {
		for _, j := range r.Jobs {
			if j.ID == id {
				return j
			}
		}
	}
	return nil
}

func (e *engine) UpdateTask(_ context.Context, req *connect.Request[runnerv1.UpdateTaskRequest]) (*connect.Response[runnerv1.UpdateTaskResponse], error) {
	if err := auth(req.Header()); err != nil {
		return nil, err
	}
	st := req.Msg.State
	e.mu.Lock()
	if j := e.jobByID(st.Id); j != nil && st.Result != runnerv1.Result_RESULT_UNSPECIFIED && st.StoppedAt != nil && !j.done {
		j.Result, j.done = st.Result, true
		j.Status = strings.ToLower(st.Result.String())
		log.Printf("job %d %s finished: %s", j.ID, j.Name, st.Result)
		if rn := e.findRun(j.RunID); rn != nil {
			all := true
			for _, jj := range rn.Jobs {
				all = all && jj.done
			}
			if all {
				rn.Status = strings.ToLower(j.Result.String())
			}
		}
		e.persist()
	}
	e.mu.Unlock()
	return connect.NewResponse(&runnerv1.UpdateTaskResponse{State: st}), nil
}

func (e *engine) UpdateLog(_ context.Context, req *connect.Request[runnerv1.UpdateLogRequest]) (*connect.Response[runnerv1.UpdateLogResponse], error) {
	if err := auth(req.Header()); err != nil {
		return nil, err
	}
	e.mu.Lock()
	if j := e.jobByID(req.Msg.TaskId); j != nil {
		// second masking pass: hide secret values in log rows (spec/ci/secrets.md)
		var secrets []string
		if b, err := os.ReadFile(filepath.Join(dataDir, "secrets.json")); err == nil {
			var all map[string]map[string]string
			if json.Unmarshal(b, &all) == nil {
				for _, m := range all {
					for _, v := range m {
						if len(v) >= 4 {
							secrets = append(secrets, v)
						}
					}
				}
			}
		}
		for _, row := range req.Msg.Rows {
			c := row.Content
			for _, s := range secrets {
				c = strings.ReplaceAll(c, s, "***")
			}
			j.logs = append(j.logs, c)
		}
		// persist log to the shared volume so the hub can serve it
		dir := filepath.Join(dataDir, "logs", strconv.FormatInt(j.RunID, 10))
		os.MkdirAll(dir, 0o755)
		os.WriteFile(filepath.Join(dir, j.Name+".log"), []byte(strings.Join(j.logs, "\n")), 0o644)
	}
	e.mu.Unlock()
	return connect.NewResponse(&runnerv1.UpdateLogResponse{AckIndex: req.Msg.Index + int64(len(req.Msg.Rows))}), nil
}

// ---------------------------------------------------------------- introspection (for the hub to proxy)

func (e *engine) handleRuns(w http.ResponseWriter, r *http.Request) {
	e.mu.Lock()
	defer e.mu.Unlock()
	json.NewEncoder(w).Encode(map[string]any{"runs": e.runs})
}

// ---------------------------------------------------------------- git serving + action proxy (from spike V8, unchanged logic)

func gitBackend(root string) http.Handler {
	return &cgi.Handler{
		Path: "/usr/lib/git-core/git-http-backend",
		Env:  []string{"GIT_PROJECT_ROOT=" + root, "GIT_HTTP_EXPORT_ALL=1"},
	}
}

type actionProxy struct {
	mu   sync.Mutex
	root string
	git  http.Handler
}

func (p *actionProxy) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	parts := strings.SplitN(strings.TrimPrefix(r.URL.Path, "/_actions/"), "/", 3)
	if len(parts) < 3 {
		http.NotFound(w, r)
		return
	}
	owner, repo, rest := parts[0], strings.TrimSuffix(parts[1], ".git"), parts[2]
	allowed := false
	for _, o := range strings.Split(allowOwn, ",") {
		allowed = allowed || o == owner
	}
	if !allowed {
		http.Error(w, "action not allowed by hub policy", http.StatusForbidden)
		return
	}
	dir := filepath.Join(p.root, owner, repo+".git")
	p.mu.Lock()
	if _, err := os.Stat(dir); err != nil {
		src := upstream + "/" + owner + "/" + repo
		if s, ok := substitutes[owner+"/"+repo]; ok {
			src = s
		}
		out, err := exec.Command("git", "clone", "-q", "--mirror", src, dir).CombinedOutput()
		if err != nil {
			p.mu.Unlock()
			http.Error(w, "upstream fetch failed: "+err.Error()+" "+string(out), http.StatusBadGateway)
			return
		}
	}
	p.mu.Unlock()
	r2 := r.Clone(r.Context())
	r2.URL.Path = "/" + owner + "/" + repo + ".git/" + rest
	p.git.ServeHTTP(w, r2)
}

// ---------------------------------------------------------------- artifacts v4 (from spike V8)

type artifact struct {
	ID        int64
	Name      string
	Job       int64
	Blocks    map[string][]byte
	Order     []string
	Data      []byte
	Size      int64
	Final     bool
	CreatedAt time.Time
}

type artifacts struct {
	mu   sync.Mutex
	next int64
	all  []*artifact
}

func str(m map[string]any, keys ...string) string {
	for _, k := range keys {
		switch v := m[k].(type) {
		case string:
			return v
		case float64:
			return strconv.FormatInt(int64(v), 10)
		case map[string]any:
			return str(v, "value")
		}
	}
	return ""
}

func sign(parts ...string) string {
	m := hmac.New(sha256.New, urlKey)
	m.Write([]byte(strings.Join(parts, "\x00")))
	return hex.EncodeToString(m.Sum(nil))
}

func (a *artifacts) twirp(w http.ResponseWriter, r *http.Request) {
	method := strings.TrimPrefix(r.URL.Path, "/twirp/github.actions.results.api.v1.ArtifactService/")
	tok := strings.TrimPrefix(r.Header.Get("Authorization"), "Bearer ")
	claims := jwt.MapClaims{}
	if _, err := jwt.ParseWithClaims(tok, claims, func(*jwt.Token) (any, error) { return jwtKey, nil },
		jwt.WithValidMethods([]string{"HS256"})); err != nil {
		http.Error(w, `{"code":"unauthenticated","msg":"bad token"}`, http.StatusUnauthorized)
		return
	}
	var scpRun, scpJob int64
	fmt.Sscanf(fmt.Sprint(claims["scp"]), "Actions.Results:%d:%d", &scpRun, &scpJob)
	var req map[string]any
	if err := json.NewDecoder(r.Body).Decode(&req); err != nil {
		http.Error(w, err.Error(), http.StatusBadRequest)
		return
	}
	if run := str(req, "workflow_run_backend_id", "workflowRunBackendId"); run != strconv.FormatInt(scpRun, 10) {
		http.Error(w, `{"code":"permission_denied","msg":"run mismatch"}`, http.StatusForbidden)
		return
	}
	name := str(req, "name", "name_filter", "nameFilter")
	base := "http://" + r.Host
	a.mu.Lock()
	defer a.mu.Unlock()
	var resp any
	switch method {
	case "CreateArtifact":
		a.next++
		art := &artifact{ID: a.next, Name: name, Job: scpJob, Blocks: map[string][]byte{}, CreatedAt: time.Now()}
		a.all = append(a.all, art)
		id := strconv.FormatInt(art.ID, 10)
		resp = map[string]any{"ok": true, "signedUploadUrl": base + "/_blob/upload?id=" + id + "&sig=" + sign("up", id)}
	case "FinalizeArtifact":
		art := a.byName(name, false)
		if art == nil {
			http.Error(w, `{"code":"not_found","msg":"no artifact"}`, http.StatusNotFound)
			return
		}
		if art.Data == nil {
			for _, b := range art.Order {
				art.Data = append(art.Data, art.Blocks[b]...)
			}
		}
		sum := sha256.Sum256(art.Data)
		art.Size, art.Final = int64(len(art.Data)), true
		want := str(req, "hash")
		log.Printf("artifacts: finalized %q (%d bytes, hash ok=%v)", name, art.Size, want == "" || want == "sha256:"+hex.EncodeToString(sum[:]))
		resp = map[string]any{"ok": true, "artifactId": strconv.FormatInt(art.ID, 10)}
	case "ListArtifacts":
		list := []any{}
		idf := str(req, "id_filter", "idFilter")
		for _, art := range a.all {
			if !art.Final || (name != "" && art.Name != name) || (idf != "" && strconv.FormatInt(art.ID, 10) != idf) {
				continue
			}
			list = append(list, map[string]any{
				"workflowRunBackendId": strconv.FormatInt(scpRun, 10), "workflowJobRunBackendId": strconv.FormatInt(art.Job, 10),
				"databaseId": strconv.FormatInt(art.ID, 10), "name": art.Name, "size": strconv.FormatInt(art.Size, 10),
				"createdAt": art.CreatedAt.UTC().Format(time.RFC3339),
			})
		}
		resp = map[string]any{"artifacts": list}
	case "GetSignedArtifactURL":
		art := a.byName(name, true)
		if art == nil {
			http.Error(w, `{"code":"not_found","msg":"no artifact"}`, http.StatusNotFound)
			return
		}
		id := strconv.FormatInt(art.ID, 10)
		resp = map[string]any{"signedUrl": base + "/_blob/download?id=" + id + "&sig=" + sign("down", id)}
	default:
		http.Error(w, `{"code":"unimplemented"}`, http.StatusNotImplemented)
		return
	}
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(resp)
}

func (a *artifacts) byName(name string, final bool) *artifact {
	for i := len(a.all) - 1; i >= 0; i-- {
		if a.all[i].Name == name && a.all[i].Final == final {
			return a.all[i]
		}
	}
	return nil
}

func (a *artifacts) blob(w http.ResponseWriter, r *http.Request) {
	q := r.URL.Query()
	id := q.Get("id")
	op := map[string]string{"/_blob/upload": "up", "/_blob/download": "down"}[r.URL.Path]
	if op == "" || !hmac.Equal([]byte(q.Get("sig")), []byte(sign(op, id))) {
		http.Error(w, "bad signature", http.StatusForbidden)
		return
	}
	n, _ := strconv.ParseInt(id, 10, 64)
	a.mu.Lock()
	defer a.mu.Unlock()
	var art *artifact
	for _, x := range a.all {
		if x.ID == n {
			art = x
		}
	}
	if art == nil {
		http.NotFound(w, r)
		return
	}
	if op == "down" {
		w.Header().Set("Content-Type", "application/zip")
		w.Write(art.Data)
		return
	}
	body, _ := io.ReadAll(r.Body)
	switch q.Get("comp") {
	case "block":
		art.Blocks[q.Get("blockid")] = body
	case "appendBlock":
		art.Data = append(art.Data, body...)
	case "blocklist":
		var bl struct {
			Latest []string `xml:"Latest"`
		}
		if err := xml.Unmarshal(body, &bl); err != nil {
			http.Error(w, err.Error(), http.StatusBadRequest)
			return
		}
		art.Order = bl.Latest
	default:
		art.Data = body
	}
	w.Header().Set("x-ms-request-id", id)
	w.WriteHeader(http.StatusCreated)
}

// ---------------------------------------------------------------- listeners

func (e *engine) jobAPI() http.Handler {
	mux := http.NewServeMux()
	git := gitBackend(filepath.Join(radHome, "storage"))
	// checkout: /<alias>.git/... or /<hex>.git/... with a job token (basic auth)
	mux.HandleFunc("/", func(w http.ResponseWriter, r *http.Request) {
		path := strings.TrimPrefix(r.URL.Path, "/")
		if strings.HasSuffix(strings.SplitN(path, "/", 2)[0], ".git") || strings.Contains(path, ".git/") {
			_, pass, _ := r.BasicAuth()
			e.mu.Lock()
			ok := false
			for _, rn := range e.runs {
				for _, j := range rn.Jobs {
					ok = ok || (pass != "" && pass == j.Token)
				}
			}
			e.mu.Unlock()
			if !ok {
				w.Header().Set("WWW-Authenticate", `Basic realm="hub"`)
				http.Error(w, "job token required", http.StatusUnauthorized)
				return
			}
			// map alias -> rid hex
			alias := strings.SplitN(path, ".git", 2)[0]
			rid := alias
			if configRID != "" {
				if y, err := gitOut(gitRepo(configRID), "cat-file", "-p", "HEAD:hub.yaml"); err == nil {
					var cfg struct {
						Repos []struct {
							Alias string `yaml:"alias"`
							RID   string `yaml:"rid"`
						} `yaml:"repos"`
					}
					if yaml.Unmarshal([]byte(y), &cfg) == nil {
						for _, rp := range cfg.Repos {
							if rp.Alias == alias {
								rid = rp.RID
							}
						}
					}
				}
			}
			hexd := strings.TrimPrefix(rid, "rad:")
			r2 := r.Clone(r.Context())
			r2.URL.Path = "/" + hexd + ".git/" + strings.SplitN(path, ".git/", 2)[1]
			git.ServeHTTP(w, r2)
			return
		}
		http.NotFound(w, r)
	})
	mux.HandleFunc("/twirp/github.actions.results.api.v1.ArtifactService/", e.arts.twirp)
	mux.HandleFunc("/_blob/", e.arts.blob)
	return mux
}

func (e *engine) runnerAPI() http.Handler {
	mux := http.NewServeMux()
	p, h := runnerv1connect.NewRunnerServiceHandler(e)
	mux.Handle("/api/actions"+p, http.StripPrefix("/api/actions", h))
	mux.Handle("/_actions/", &actionProxy{root: filepath.Join(dataDir, "actions"), git: gitBackend(filepath.Join(dataDir, "actions"))})
	mux.HandleFunc("/api/internal/trigger", e.handleTrigger)
	mux.HandleFunc("/api/internal/runs", e.handleRuns)
	return mux
}

func main() {
	// shared secret for registry push tokens (hub reads it via HUB_DATA)
	os.MkdirAll(dataDir, 0o755)
	if _, err := os.Stat(filepath.Join(dataDir, "registry-secret")); err != nil {
		os.WriteFile(filepath.Join(dataDir, "registry-secret"), []byte(hex.EncodeToString(randBytes(32))), 0o600)
	}
	if runnerUUID == "" || runnerTok == "" {
		runnerUUID = hex.EncodeToString(randBytes(16))
		runnerTok = hex.EncodeToString(randBytes(20))
		os.MkdirAll(dataDir, 0o755)
		b, _ := json.Marshal(map[string]string{"uuid": runnerUUID, "token": runnerTok})
		os.WriteFile(filepath.Join(dataDir, "runner-creds.json"), b, 0o600)
		log.Printf("generated runner credentials -> %s/runner-creds.json", dataDir)
	}
	e := &engine{arts: &artifacts{}}
	go func() { log.Fatal(http.ListenAndServe(listenJob, e.jobAPI())) }()
	log.Printf("engine: job API on %s, runner API on %s", listenJob, listenRnr)
	log.Fatal(http.ListenAndServe(listenRnr, e.runnerAPI()))
}
