<script lang="ts">
  let { data } = $props();
</script>

<svelte:head><title>Admin — Radicle Hub</title></svelte:head>

<main>
  <h1>Hub admin</h1>
  <p>health: {data.health}</p>
  <h2>Config</h2>
  {#if data.status}
    <p>config head: <code>{data.status.config_head ?? 'not loaded'}</code></p>
    <p>hub did: <code>{data.status.hub_did}</code></p>
  {:else}
    <p>config status unavailable</p>
  {/if}
  <h2>Repos</h2>
  <ul>
    {#each data.repos as repo}
      <li><a href="/{repo.alias}">{repo.alias}</a> ({repo.visibility}, ci {repo.ci_enabled ? 'on' : 'off'})</li>
    {/each}
  </ul>
  <p>Add/remove repos: edit <code>hub.yaml</code> in the config repo (signed commit) — v1 admin login in phase 4.</p>
</main>
