export const prerender = true;
export const ssr = true;

export async function load({ fetch }) {
  try {
    const r = await fetch('/api/hub/v1/repos');
    const j = await r.json();
    return { repos: j.items ?? [] };
  } catch {
    return { repos: [] }; // prerendering at build time has no API
  }
}
