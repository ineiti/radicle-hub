<script lang="ts">
  // v1 login (spec/identity/login.md#v1-login): sign the challenge with your
  // node key via ssh-agent: python3 scripts/sign-challenge.py <did> <message>
  let did = $state('');
  let challenge = $state<{ nonce: string; message: string } | null>(null);
  let signature = $state('');
  let error = $state('');
  let loggedIn = $state('');

  async function start() {
    error = '';
    const r = await fetch('/api/hub/v1/auth/challenge', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ did })
    });
    if (!r.ok) { error = await r.text(); return; }
    challenge = await r.json();
  }

  async function submit() {
    error = '';
    const r = await fetch('/api/hub/v1/auth/login', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ did, nonce: challenge!.nonce, signature })
    });
    if (!r.ok) { error = await r.text(); return; }
    loggedIn = (await r.json()).did;
  }
</script>

<svelte:head><title>Login — Radicle Hub</title></svelte:head>

<main>
  <h1>Login</h1>
  {#if loggedIn}
    <p>Logged in as <code>{loggedIn}</code>. <a href="/admin">Admin</a></p>
  {:else}
    <label>Your DID (node key): <input bind:value={did} placeholder="z6Mk…" size="50" /></label>
    <button onclick={start}>Get challenge</button>
    {#if challenge}
      <p>Sign this message with your node key (existing ssh tooling, no extra script):</p>
      <pre>{challenge.message}</pre>
      <code>printf '%s' &lt;message&gt; &gt; /tmp/msg &amp;&amp; ssh-keygen -Y sign -n radicle-hub-login -f $RAD_HOME/keys/radicle /tmp/msg &amp;&amp; cat /tmp/msg.sig</code>
      <p>(alternative: <code>python3 scripts/sign-challenge.py {did} &lt;message&gt;</code> via ssh-agent)</p>
      <label>Signature (SSHSIG or base64): <textarea bind:value={signature} rows="6" cols="80"></textarea></label>
      <button onclick={submit}>Log in</button>
    {/if}
    {#if error}<p style="color:red">{error}</p>{/if}
  {/if}
</main>
