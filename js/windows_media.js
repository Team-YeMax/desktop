(() => {
  if (window !== window.top || location.origin !== 'https://web.max.ru') return;

  function box(view, offset, end) {
    if (offset + 8 > end) throw new Error('Incomplete MP4 header');
    const size = view.getUint32(offset);
    if (size < 8 || size > end - offset) throw new Error('Unsupported MP4 box');
    const type = String.fromCharCode(...new Uint8Array(view.buffer, offset + 4, 4));
    return { type, size };
  }

  function relocateChunks(view, start, end, mediaStart, mediaEnd, depth = 0) {
    const containers = ['trak', 'mdia', 'minf', 'stbl'];
    let count = 0;
    for (let pos = start; pos < end;) {
      const { type, size } = box(view, pos, end);
      if (type === 'mvex' || type === 'cmov' || type === 'saio') throw new Error('Unsupported MP4 layout');
      if (type === containers[depth]) {
        count += relocateChunks(view, pos + 8, pos + size, mediaStart, mediaEnd, depth + 1);
      } else if (depth === containers.length && (type === 'stco' || type === 'co64')) {
        const width = type === 'stco' ? 4 : 8;
        const entries = view.getUint32(pos + 12);
        if (size !== 16 + entries * width) throw new Error('Invalid chunk table');
        for (let i = pos + 16; i < pos + size; i += width) {
          const offset = width === 4 ? view.getUint32(i) : Number(view.getBigUint64(i));
          const next = offset + view.byteLength;
          if (offset < mediaStart || offset >= mediaEnd || (width === 4 && next > 0xffffffff)) {
            throw new Error('Invalid chunk offset');
          }
          if (width === 4) view.setUint32(i, next);
          else view.setBigUint64(i, BigInt(next));
        }
        count += entries;
      }
      pos += size;
    }
    return count;
  }

  async function prepareVideo(file) {
    if (!/\.mp4$/i.test(file.name) || !file.size) return file;
    const options = { type: 'video/mp4', lastModified: file.lastModified };
    const typed = file.type === options.type ? file : new File([file], file.name, options);
    try {
      let media = -1;
      let pos = 0;
      for (let i = 0; i < 32 && pos < file.size; i++) {
        const header = new DataView(await file.slice(pos, pos + 8).arrayBuffer());
        const { type, size } = box(header, 0, file.size - pos);
        if (pos === 0 && type !== 'ftyp') return file;
        if (type === 'moov') {
          if (media < 0 || pos + size !== file.size || size > 8388608) return typed;
          const metadata = new DataView(await file.slice(pos).arrayBuffer());
          if (!relocateChunks(metadata, 8, size, media + 8, pos)) return typed;
          return new File([file.slice(0, media), metadata, file.slice(media, pos)], file.name, options);
        }
        if (media >= 0 || !['ftyp', 'wide', 'free', 'mdat'].includes(type)) return typed;
        if (type === 'mdat') media = pos;
        pos += size;
      }
    } catch {
      return typed;
    }
    return typed;
  }

  const pending = new WeakMap();
  const replay = new WeakSet();
  async function selectMedia(event) {
    const input = event.target;
    if (!(input instanceof HTMLInputElement) || input.type !== 'file' || replay.has(event)) return;
    const files = input.files;
    if (!files || !/video\/|\.mp4/i.test(input.accept)) return;
    if (pending.get(input) === files) {
      event.stopImmediatePropagation();
      return;
    }
    const selected = Array.from(files);
    if (!selected.some(file => /\.mp4$/i.test(file.name))) return;
    event.stopImmediatePropagation();
    pending.set(input, files);
    let timer;
    try {
      const fallback = new Promise(resolve => {
        timer = setTimeout(() => resolve(selected), 3000);
      });
      const prepared = await Promise.race([Promise.all(selected.map(prepareVideo)), fallback]);
      if (files !== input.files || pending.get(input) !== files) return;
      if (prepared.some((file, i) => file !== selected[i])) {
        const transfer = new DataTransfer();
        for (const file of prepared) transfer.items.add(file);
        input.files = transfer.files;
      }
    } catch (error) {
      console.warn('[YeMax] Using original video selection', error);
    } finally {
      clearTimeout(timer);
      if (pending.get(input) === files) pending.delete(input);
    }

    for (const type of event.type === 'input' ? ['input', 'change'] : ['change']) {
      const next = new Event(type, { bubbles: true, composed: type === 'input' });
      replay.add(next);
      input.dispatchEvent(next);
    }
  }

  window.addEventListener('input', selectMedia, true);
  window.addEventListener('change', selectMedia, true);
})();
