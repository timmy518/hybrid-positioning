"use strict";

// Only the packaged viewer embeds the compiled Rust module. It has no imports.
// A new instance and memory are used for every input file.
const HPWeb = (() => {
  function* decisions(bytes, text, mode = 0, speed = 0) {
    if (![0, 1, 2].includes(mode) || !Number.isFinite(speed) || speed < 0) {
      throw new Error("policy");
    }
    const module = new WebAssembly.Module(bytes);
    if (WebAssembly.Module.imports(module).length) throw new Error("module");
    const api = new WebAssembly.Instance(module).exports;
    const encoder = new TextEncoder();
    const decoder = new TextDecoder("utf-8", { fatal: true });
    if (api.hp_begin(mode, speed) !== 1) throw new Error("policy");
    const start = api.hp_buffer();
    try {
      let line = 0;
      // One LF at the end terminates the last record. Empty interior lines
      // are invalid on the native CLI and in this adapter.
      const content = text.endsWith("\n") ? text.slice(0, -1) : text;
      for (const raw of content.split("\n")) {
        line++;
        const record = encoder.encode(raw.endsWith("\r") ? raw.slice(0, -1) : raw);
        if (record.byteLength > 65536) throw Object.assign(new Error("input"), { line });
        new Uint8Array(api.memory.buffer, start, record.byteLength).set(record);
        const len = api.hp_line(record.byteLength);
        if (!len) throw Object.assign(new Error("input"), { line });
        // Rust may have grown linear memory while serializing the decision.
        yield decoder.decode(new Uint8Array(api.memory.buffer, start, len));
      }
    } finally {
      api.hp_end();
    }
  }

  return { decisions };
})();

if (typeof module !== "undefined") module.exports = HPWeb;
