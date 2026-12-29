export async function load({ fetch, params }) {
  const alias = params.alias;
  const r = await fetch(`/api/hub/v1/repos/${alias}`);
  if (!r.ok) throw new Error(`repo not found: ${r.status}`);
  const repo = await r.json();
  // README at HEAD, if any
  const tree = await (await fetch(`/api/hub/v1/repos/${alias}/tree/HEAD/`)).json();
  const readme = (tree.items ?? []).find((i: any) => /^readme(\.md)?$/i.test(i.path));
  let readmeText = '';
  if (readme) {
    const b = await (await fetch(`/api/hub/v1/repos/${alias}/blob/HEAD/${readme.path}`)).json();
    readmeText = atob(b.content ?? '');
  }
  return { repo, readmeText, alias };
}
