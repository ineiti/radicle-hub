<script lang="ts">
  let { data } = $props();
</script>

<svelte:head><title>{data.alias} {data.path} — Radicle Hub</title></svelte:head>

<main>
  <p><a href="/{data.alias}">← {data.alias}</a></p>
  <h1>{data.alias} <small>@ {data.ref}{data.path ? ' / ' + data.path : ''}</small></h1>
  <table>
    <tbody>
      {#each data.items as item}
        <tr>
          <td>{item.type === 'tree' ? '📁' : '📄'}</td>
          <td>
            {#if item.type === 'tree'}
              <a href="/{data.alias}/tree/{data.ref}/{data.path}{data.path ? '/' : ''}{item.path}">{item.path}/</a>
            {:else}
              <a href="/{data.alias}/blob/{data.ref}/{data.path}{data.path ? '/' : ''}{item.path}">{item.path}</a>
            {/if}
          </td>
          <td>{item.size}</td>
        </tr>
      {/each}
    </tbody>
  </table>
</main>
