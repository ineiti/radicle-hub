export async function load({ fetch, params }) {
  const { alias, ref, path } = params;
  const p = path ? `/${path}` : '';
  const r = await fetch(`/api/hub/v1/repos/${alias}/tree/${ref}${p}/`);
  if (!r.ok) throw new Error(`tree not found: ${r.status}`);
  const j = await r.json();
  return { alias, ref, path: path ?? '', items: j.items ?? [] };
}
