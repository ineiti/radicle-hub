<script lang="ts">
  let { data } = $props();
</script>

<svelte:head><title>Radicle Hub</title></svelte:head>

<main>
  <h1>Radicle Hub</h1>
  <p>Repositories served by this hub:</p>
  <ul>
    {#each data.repos as repo}
      <li><a href="/{repo.alias}">{repo.alias}</a> <code>{repo.rid}</code></li>
    {/each}
  </ul>
  <p><a href="/admin">Admin</a></p>
</main>
