const loading = document.getElementById('loading');

async function start() {
  const wasm = await import('./wasm/popmax_web.js');
  await wasm.default();
  wasm.run(window.location.origin);
  loading?.remove();
}

start().catch((error) => {
  console.error(error);
  if (loading) {
    loading.id = 'error';
    loading.textContent = `Failed to start: ${error.message || error}`;
  }
});
