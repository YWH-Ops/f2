#!/usr/bin/env node
/** Browser-only algorithm checks; run through tests/algorithm-browser.html. */
// Browser-compatible assertions: this module has no Node dependencies.
const assert = {
  equal(actual, expected, message = '') {
    if (actual !== expected) throw new Error(`${message} expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
  },
  deepEqual(actual, expected, message = '') {
    const a = JSON.stringify(actual);
    const b = JSON.stringify(expected);
    if (a !== b) throw new Error(`${message} expected ${b}, got ${a}`);
  },
  ok(value, message = '') {
    if (!value) throw new Error(message || 'Expected a truthy value');
  },
};
export async function runSegmentationTests({ createCanvas, segmentImage, extractManualRegions, imageDataFromCanvas, extractFeatures, groupBySimilarity, createZip }) {
  const results = [];
  function test(name, fn) {
    return Promise.resolve(fn()).then(() => results.push({ name, status: 'PASS' }));
  }

  function canvas(width, height, draw) {
    const c = createCanvas(width, height);
    draw(c.getContext('2d'), width, height);
    return c;
  }

  await test('透明背景按 alpha 提取并裁切', async () => {
    const c = canvas(120, 100, (ctx) => {
      ctx.clearRect(0, 0, 120, 100);
      ctx.fillStyle = '#ff0000';
      ctx.fillRect(12, 18, 20, 24);
      ctx.fillStyle = '#00ff00';
      ctx.fillRect(72, 60, 30, 20);
    });
    const result = await segmentImage(c, { backgroundMode: 'auto', minArea: 10, padding: 0 });
    assert.equal(result.mode, 'transparent');
    assert.equal(result.candidates.length, 2);
    assert.deepEqual(result.candidates.map((x) => [x.width, x.height]), [[20, 24], [30, 20]]);
    for (const candidate of result.candidates) {
      const data = imageDataFromCanvas(candidate.canvas).data;
      for (let i = 3; i < data.length; i += 4) assert.ok(data[i] > 0);
    }
  });

  await test('非白色边缘背景自动估计，不使用固定白色', async () => {
    const c = canvas(100, 100, (ctx) => {
      ctx.fillStyle = '#243b32';
      ctx.fillRect(0, 0, 100, 100);
      ctx.fillStyle = '#e5b85c';
      ctx.fillRect(20, 20, 22, 22);
      ctx.fillStyle = '#78bfa6';
      ctx.fillRect(60, 58, 25, 25);
    });
    const result = await segmentImage(c, { backgroundMode: 'auto', tolerance: 30, minArea: 10, padding: 0 });
    assert.equal(result.mode, 'color');
    assert.equal(result.backgroundHex, '#243b32');
    assert.equal(result.candidates.length, 2);
  });

  await test('最小面积过滤杂点，连接间隙桥接断点', async () => {
    const c = canvas(100, 80, (ctx) => {
      ctx.fillStyle = '#ffffff';
      ctx.fillRect(0, 0, 100, 80);
      ctx.fillStyle = '#202020';
      ctx.fillRect(10, 10, 2, 2);
      ctx.fillRect(30, 20, 16, 16);
      ctx.fillRect(49, 20, 2, 16);
    });
    const filtered = await segmentImage(c, { backgroundMode: 'color', tolerance: 20, minArea: 10, gap: 0 });
    assert.equal(filtered.candidates.length, 2);
    const joined = await segmentImage(c, { backgroundMode: 'color', tolerance: 20, minArea: 10, gap: 2 });
    assert.equal(joined.candidates.length, 1);
  });

  await test('矩形与套索只保留选区内部', () => {
    const c = canvas(100, 100, (ctx) => {
      ctx.fillStyle = '#ffffff';
      ctx.fillRect(0, 0, 100, 100);
      ctx.fillStyle = '#303030';
      ctx.fillRect(10, 10, 30, 30);
      ctx.fillRect(65, 60, 25, 25);
    });
    const regions = [
      { tool: 'rect', bounds: { x: 8, y: 8, width: 34, height: 34 } },
      { tool: 'lasso', points: [{ x: 62, y: 57 }, { x: 94, y: 57 }, { x: 94, y: 89 }, { x: 62, y: 89 }, { x: 62, y: 57 }], bounds: { x: 62, y: 57, width: 32, height: 32 } },
    ];
    const candidates = extractManualRegions(c, regions, { backgroundMode: 'color', tolerance: 20, padding: 0 });
    assert.equal(candidates.length, 2);
    assert.deepEqual(candidates.map((x) => [x.width, x.height]), [[30, 30], [25, 25]]);
  });

  await test('相似特征能区分不同形状并保持同形聚合', () => {
    const circle = canvas(64, 64, (ctx) => {
      ctx.clearRect(0, 0, 64, 64);
      ctx.fillStyle = '#d3a84d'; ctx.beginPath(); ctx.arc(32, 32, 22, 0, Math.PI * 2); ctx.fill();
    });
    const circle2 = canvas(64, 64, (ctx) => {
      ctx.clearRect(0, 0, 64, 64);
      ctx.fillStyle = '#d9b25c'; ctx.beginPath(); ctx.arc(32, 32, 21, 0, Math.PI * 2); ctx.fill();
    });
    const bar = canvas(96, 32, (ctx) => {
      ctx.clearRect(0, 0, 96, 32);
      ctx.fillStyle = '#527d68'; ctx.fillRect(4, 10, 88, 12);
    });
    const assets = [circle, circle2, bar].map((c, index) => ({ id: String(index), name: String(index), features: extractFeatures(imageDataFromCanvas(c)) }));
    const groups = groupBySimilarity(assets, 0.29);
    assert.equal(groups.length, 2);
    assert.equal(groups.find((g) => g.assets.length === 2).assets.length, 2);
  });

  await test('ZIP 包含 UTF-8 文件名和完整 CRC 条目', async () => {
    const zip = await createZip([
      { name: 'sprites/房屋_01.png', content: new Uint8Array([137, 80, 78, 71]) },
      { name: 'manifest.json', content: '{"ok":true}' },
    ]);
    const bytes = new Uint8Array(await zip.arrayBuffer());
    const view = new DataView(bytes.buffer);
    assert.equal(view.getUint32(0, true), 0x04034b50);
    const eocd = bytes.length - 22;
    assert.equal(view.getUint32(eocd, true), 0x06054b50);
    assert.equal(view.getUint16(eocd + 10, true), 2);
    assert.ok(bytes.length > 100);
  });

  return results;
}
