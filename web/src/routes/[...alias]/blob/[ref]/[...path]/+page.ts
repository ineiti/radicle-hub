export async function load({ fetch, params }) {
  const { alias, ref, path } = params;
  const r = await fetch(`/api/hub/v1/repos/${alias}/blob/${ref}/${path}`);
  if (!r.ok) throw new Error(`blob not found: ${r.status}`);
  const b = await r.json();
  return { alias, ref, path, text: atob(b.content ?? ''), size: b.size };
}
