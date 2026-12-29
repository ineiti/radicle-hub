import { redirect } from '@sveltejs/kit';

// Page-level raw URL /<alias>/raw/<ref>/<path> → API raw (served with CSP: sandbox)
export function load({ params }) {
  throw redirect(302, `/api/hub/v1/repos/${params.alias}/raw/${params.ref}/${params.path ?? ''}`);
}
