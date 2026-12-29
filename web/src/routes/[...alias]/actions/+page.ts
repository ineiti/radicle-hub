export async function load({ fetch, params }) {
  const r = await fetch(`/api/hub/v1/repos/${params.alias}/actions/runs`);
  const j = await r.json();
  return { alias: params.alias, runs: j.items ?? [] };
}
