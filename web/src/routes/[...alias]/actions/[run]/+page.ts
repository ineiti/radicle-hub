export async function load({ fetch, params }) {
  const r = await fetch(`/api/hub/v1/repos/${params.alias}/actions/runs`);
  const j = await r.json();
  const run = (j.items ?? []).find((x: any) => String(x.id) === params.run);
  if (!run) throw new Error('run not found');
  const jobs = await Promise.all(
    (run.jobs ?? []).map(async (job: any) => {
      const lr = await fetch(`/api/hub/v1/repos/${params.alias}/actions/runs/${params.run}/jobs/${job.name}/log`);
      return { ...job, log: lr.ok ? await lr.text() : '' };
    })
  );
  return { alias: params.alias, run: { ...run, jobs } };
}
