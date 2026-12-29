<script lang="ts">
  let { data } = $props();
</script>

<svelte:head><title>{data.alias} — Radicle Hub</title></svelte:head>

<main>
  <p><a href="/">← all repos</a></p>
  <h1>{data.alias}</h1>
  <p><code>{data.repo.rid}</code> · visibility {data.repo.visibility} · ci {data.repo.ci_enabled ? 'on' : 'off'}</p>
  <nav>
    <a href="/{data.alias}/tree/HEAD/">Code</a> ·
    <a href="/{data.alias}/commits">Commits</a> ·
    <a href="/{data.alias}/actions">Actions</a>
  </nav>
  {#if data.readmeText}
    <h2>README</h2>
    <pre>{data.readmeText}</pre>
  {/if}
</main>
