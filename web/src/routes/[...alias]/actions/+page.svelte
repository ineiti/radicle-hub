<script lang="ts">
  let { data } = $props();
</script>

<svelte:head><title>Actions — {data.alias}</title></svelte:head>

<main>
  <p><a href="/{data.alias}">← {data.alias}</a></p>
  <h1>Actions</h1>
  {#if data.runs.length === 0}
    <p>No runs yet. Push a commit with a <code>.github/workflows/*.yml</code> to trigger CI.</p>
  {/if}
  <ul>
    {#each data.runs as run}
      <li>
        <a href="/{data.alias}/actions/{run.id}">run #{run.id}</a>
        {run.trigger} @ <code>{String(run.sha).slice(0, 7)}</code> — <strong>{run.status}</strong>
      </li>
    {/each}
  </ul>
</main>
