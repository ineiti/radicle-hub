<script lang="ts">
  let { data } = $props();
</script>

<svelte:head><title>{data.path} — {data.alias}</title></svelte:head>

<main>
  <p><a href="/{data.alias}/tree/{data.ref}/">← back to tree</a> ·
     <a href="/{data.alias}/raw/{data.ref}/{data.path}">raw</a></p>
  <h1>{data.path}</h1>
  <pre>{data.text}</pre>
</main>
