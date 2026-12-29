export async function load({ fetch }) {
  const [health, repos] = await Promise.all([
    fetch('/healthz').then((r) => r.text()),
    fetch('/api/hub/v1/repos').then((r) => r.json())
  ]);
  const status = await fetch('/api/hub/v1/admin/status').then((r) => (r.ok ? r.json() : null));
  return { health, repos: repos.items ?? [], status };
}
