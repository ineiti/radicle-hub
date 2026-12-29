<script lang="ts">
  let { data } = $props();
</script>

<svelte:head><title>Commits — {data.alias}</title></svelte:head>

<main>
  <p><a href="/{data.alias}">← {data.alias}</a></p>
  <h1>Commits</h1>
  <ul>
    {#each data.commits as c}
      <li><code>{c.sha.slice(0, 7)}</code> {c.message} <small>— {c.author.name}</small></li>
    {/each}
  </ul>
</main>
