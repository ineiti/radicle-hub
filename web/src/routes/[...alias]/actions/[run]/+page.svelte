<script lang="ts">
  let { data } = $props();
</script>

<svelte:head><title>Run #{data.run.id} — {data.alias}</title></svelte:head>

<main>
  <p><a href="/{data.alias}/actions">← all runs</a></p>
  <h1>Run #{data.run.id} — {data.run.status}</h1>
  <p>{data.run.trigger} @ <code>{data.run.sha}</code> in <code>{data.run.repo}</code></p>
  {#each data.run.jobs as job}
    <h2>{job.name} — {job.status}</h2>
    <pre style="max-height: 20em; overflow: auto">{job.log || '(no log yet)'}</pre>
  {/each}
</main>
