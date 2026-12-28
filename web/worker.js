// Paints pieces of the game's artwork away from the main thread. This is the same wasm file as the
// game, but `main` is never called, so nothing it would import is ever needed.
(async () => {
    try {
        const file = await fetch('urinium.wasm');
        const module = await WebAssembly.compile(await file.arrayBuffer());
        const imports = {};
        for (const { module: from, name, kind } of WebAssembly.Module.imports(module)) {
            if (kind === 'function') (imports[from] ??= {})[name] = () => 0;
        }
        const { exports } = await WebAssembly.instantiate(module, imports);
        onmessage = ({ data }) => {
            const at = exports.urinium_work(...data);
            const bytes = new Uint8Array(exports.memory.buffer, at, exports.urinium_work_size()).slice();
            postMessage(bytes, [bytes.buffer]);
        };
        postMessage('ready');
    } catch (e) {
        postMessage('failed');
    }
})();
