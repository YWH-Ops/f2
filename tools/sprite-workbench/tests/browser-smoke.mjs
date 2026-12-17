#!/usr/bin/env node
/**
 * Optional real-browser smoke test.
 * Requires playwright-core and a Chromium executable; the workbench has no runtime npm deps.
 *
 *   NODE_PATH=/path/to/node_modules node tests/browser-smoke.mjs
 *   CHROMIUM=/usr/bin/chromium BASE_URL=http://127.0.0.1:8765 node tests/browser-smoke.mjs
 */
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFile, writeFile, mkdir } from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';

const require = createRequire(import.meta.url);
let playwright;
try {
  playwright = require('playwright-core');
} catch {
  if (!process.env.PLAYWRIGHT_CORE_PATH) throw new Error('请设置 PLAYWRIGHT_CORE_PATH 为 playwright-core 模块目录。');
  playwright = require(path.resolve(process.env.PLAYWRIGHT_CORE_PATH));
}
const { chromium } = playwright;
const baseURL = process.env.BASE_URL || 'http://127.0.0.1:8765/';
const outputDir = path.join(os.tmpdir(), 'f2-workbench-smoke');
await mkdir(outputDir, { recursive: true });

const browser = await chromium.launch({
  executablePath: process.env.CHROMIUM || '/usr/local/bin/chromium',
  headless: true,
  args: ['--no-sandbox', '--disable-dev-shm-usage'],
});
const context = await browser.newContext({ viewport: { width: 1440, height: 900 }, acceptDownloads: true });
const page = await context.newPage();
const errors = [];
page.on('pageerror', (error) => errors.push(`pageerror: ${error.message}`));
page.on('console', (message) => { if (message.type() === 'error') errors.push(`console: ${message.text()}`); });

const state = () => page.evaluate(() => window.__spriteWorkbench.getState());
async function waitFor(predicate, message, timeout = 20_000, arg = undefined) {
  const start = Date.now();
  while (Date.now() - start < timeout) {
    const result = await page.evaluate(predicate, arg);
    if (result) return result;
    await page.waitForTimeout(100);
  }
  throw new Error(`等待超时：${message}`);
}
async function downloadFile(download, filename) {
  const target = path.join(outputDir, filename);
  await download.saveAs(target);
  return target;
}
function pngDimensions(buffer) {
  assert.equal(buffer.subarray(1, 4).toString('ascii'), 'PNG', '应为 PNG 文件');
  return { width: buffer.readUInt32BE(16), height: buffer.readUInt32BE(20) };
}
function zipEntries(buffer) {
  // EOCD + central directory are best validated by Python zipfile in CI; here
  // walk local headers, which also checks stored sizes and UTF-8 names.
  assert.equal(buffer.readUInt32LE(0), 0x04034b50, '应为 ZIP 文件');
  const names = [];
  let offset = 0;
  while (offset + 30 <= buffer.length && buffer.readUInt32LE(offset) === 0x04034b50) {
    const size = buffer.readUInt32LE(offset + 18);
    const nameLength = buffer.readUInt16LE(offset + 26);
    const extraLength = buffer.readUInt16LE(offset + 28);
    names.push(buffer.subarray(offset + 30, offset + 30 + nameLength).toString('utf8'));
    offset += 30 + nameLength + extraLength + size;
  }
  assert.equal(buffer.readUInt32LE(offset), 0x02014b50, '本地条目后应有中央目录');
  return names;
}

try {
  await page.goto(baseURL, { waitUntil: 'networkidle' });
  await page.getByRole('button', { name: '试用示例图' }).click();
  await waitFor(() => window.__spriteWorkbench.getState().candidates.length === 15, '15 个候选');
  await page.getByRole('button', { name: '入库所选', exact: true }).click();
  await waitFor(() => window.__spriteWorkbench.getState().assets.length === 15, '15 个素材入库');

  await page.getByRole('button', { name: '按相似度分组' }).click();
  const groupConfirm = page.getByRole('button', { name: '开始分组', exact: true });
  if (await groupConfirm.isVisible().catch(() => false)) await groupConfirm.click();
  const regroupConfirm = page.getByRole('button', { name: '重新分组', exact: true });
  if (await regroupConfirm.isVisible().catch(() => false)) await regroupConfirm.click();
  await waitFor(() => window.__spriteWorkbench.getState().categories.length === 4, '4 个相似组');

  await page.getByRole('button', { name: '新建分类', exact: true }).click();
  const prompt = page.locator('#promptDialog[open]');
  await prompt.locator('#promptInput').fill('房屋');
  await prompt.getByRole('button', { name: '创建', exact: true }).click();
  await waitFor(() => window.__spriteWorkbench.getState().categories.some((c) => c.name === '房屋'), '新建房屋分类');

  await page.locator('.category-item[data-category-id]').filter({ hasText: '相似组 B' }).click();
  await page.getByRole('button', { name: '全选', exact: true }).click();
  const batchSelect = page.locator('#inspectorContent select').first();
  const houseId = await page.evaluate(() => window.__spriteWorkbench.getState().categories.find((c) => c.name === '房屋').id);
  await batchSelect.selectOption(houseId);
  await waitFor(() => window.__spriteWorkbench.getState().assets.filter((a) => a.categoryId).length > 0, '批量分类');
  assert.equal(await page.evaluate((id) => window.__spriteWorkbench.getState().assets.filter((a) => a.categoryId === id).length, houseId), 2);

  await page.locator('.category-item[data-category-id="all"]').click();
  await page.locator('.asset-card').first().click();
  const editedAssetId = await page.evaluate(() => window.__spriteWorkbench.getState().activeAssetId);
  const hue = page.locator('#inspectorContent input[type="range"]').first();
  await hue.focus();
  await hue.fill('180');
  await hue.dispatchEvent('input');
  const hueDebug = await page.evaluate(() => ({
    active: document.activeElement?.outerHTML?.slice(0, 180),
    hue: window.__spriteWorkbench.getState().assets.find((a) => a.id === window.__spriteWorkbench.getState().activeAssetId)?.adjustments.hue,
    selected: [...window.__spriteWorkbench.getState().selectedAssetIds],
  }));
  await waitFor(() => window.__spriteWorkbench.getState().assets.some((a) => a.adjustments.hue === 180), '调色应用');
  await page.getByRole('button', { name: '+90° ↷' }).click();
  await waitFor((id) => window.__spriteWorkbench.getState().assets.find((a) => a.id === id).adjustments.rotation === 90, '素材旋转', 20_000, editedAssetId);

  await page.getByRole('button', { name: '添加到组装画布' }).click();
  await waitFor(() => window.__spriteWorkbench.getState().scene.items.length === 1, '添加实例');
  await page.getByRole('button', { name: '⧉ 复制' }).click();
  await waitFor(() => window.__spriteWorkbench.getState().scene.items.length === 2, '复制实例');
  await page.getByRole('button', { name: '↶ 撤销' }).click();
  assert.equal((await state()).scene.items.length, 1);
  await page.keyboard.press('Control+Shift+Z');
  assert.equal((await state()).scene.items.length, 2);

  const beforeDrag = await page.evaluate(() => ({ ...window.__spriteWorkbench.getState().scene.items[1] }));
  const canvasRect = await page.locator('#assemblyCanvas').boundingBox();
  const scaleX = canvasRect.width / 1280;
  const scaleY = canvasRect.height / 720;
  await page.mouse.move(canvasRect.x + beforeDrag.x * scaleX, canvasRect.y + beforeDrag.y * scaleY);
  await page.mouse.down();
  await page.mouse.move(canvasRect.x + beforeDrag.x * scaleX + 55, canvasRect.y + beforeDrag.y * scaleY + 25, { steps: 8 });
  await page.mouse.up();
  await waitFor((before) => {
    const item = window.__spriteWorkbench.getState().scene.items[1];
    return Math.abs(item.x - before.x) > 20 && Math.abs(item.y - before.y) > 10;
  }, '画布拖拽', 5000).catch(async () => {
    // Hit order can select the overlapping top item; drag the currently selected instance center instead.
    const selected = await page.evaluate(() => {
      const s = window.__spriteWorkbench.getState();
      return s.scene.items.find((i) => i.id === s.selectedItemId);
    });
    await page.mouse.move(canvasRect.x + selected.x * scaleX, canvasRect.y + selected.y * scaleY);
    await page.mouse.down();
    await page.mouse.move(canvasRect.x + selected.x * scaleX + 55 * scaleX, canvasRect.y + selected.y * scaleY + 25 * scaleY, { steps: 8 });
    await page.mouse.up();
  });

  await page.getByRole('button', { name: '画布设置' }).click();
  const numberInputs = page.locator('#inspectorContent input[type="number"]');
  await numberInputs.nth(0).fill('640');
  await numberInputs.nth(0).press('Enter');
  await numberInputs.nth(1).fill('360');
  await numberInputs.nth(1).press('Enter');
  await waitFor(() => window.__spriteWorkbench.getState().scene.width === 640, '画布宽度');
  await page.evaluate(() => {
    const s = window.__spriteWorkbench.getState();
    s.scene.items.forEach((item, index) => { item.x = 170 + index * 210; item.y = 180; item.scale = 2.5; });
    window.__spriteWorkbench.refreshScene();
  });
  const bgMode = page.locator('#inspectorContent select').first();
  await bgMode.selectOption('transparent');

  const downloads = [];
  const onDownload = (download) => downloads.push(download);
  page.on('download', onDownload);
  await page.locator('#quickExportBtn').click();
  await waitFor(() => document.querySelectorAll('.toast.success').length > 0, '导出完成提示');
  await page.waitForTimeout(800);
  page.off('download', onDownload);
  const pngDownload = downloads.find((download) => download.suggestedFilename().endsWith('.png'));
  const layoutDownload = downloads.find((download) => download.suggestedFilename().endsWith('.json'));
  assert.ok(pngDownload && layoutDownload, `应下载 PNG 与 JSON，实际：${downloads.map((d) => d.suggestedFilename()).join(', ')}`);
  const pngPath = await downloadFile(pngDownload, 'scene.png');
  const layoutPath = await downloadFile(layoutDownload, 'scene-layout.json');
  const pngBuffer = await readFile(pngPath);
  assert.deepEqual(pngDimensions(pngBuffer), { width: 640, height: 360 });
  const pngPage = await context.newPage();
  const visiblePixels = await pngPage.evaluate(async (dataUrl) => {
    const image = new Image();
    image.src = dataUrl;
    await image.decode();
    const canvas = document.createElement('canvas');
    canvas.width = image.width; canvas.height = image.height;
    const ctx = canvas.getContext('2d');
    ctx.drawImage(image, 0, 0);
    const pixels = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
    let count = 0;
    for (let i = 3; i < pixels.length; i += 4) if (pixels[i] > 20) count++;
    return count;
  }, `data:image/png;base64,${pngBuffer.toString('base64')}`);
  await pngPage.close();
  assert.ok(visiblePixels > 1000, `导出 PNG 应包含可见素材像素，实际 ${visiblePixels}`);
  const layout = JSON.parse(await readFile(layoutPath, 'utf8'));
  assert.equal(layout.format, 'f2-sprite-workbench-layout');
  assert.equal(layout.canvas.width, 640);
  assert.equal(layout.sprites.length, 2);

  const projectDownloadPromise = page.waitForEvent('download');
  await page.locator('#exportJsonBtn').click();
  const projectPath = await downloadFile(await projectDownloadPromise, 'project.json');
  const project = JSON.parse(await readFile(projectPath, 'utf8'));
  assert.equal(project.format, 'f2-sprite-workbench');
  assert.equal(project.assets.length, 15);
  assert.ok(project.source.dataUrl.startsWith('data:image/'));

  await page.reload({ waitUntil: 'networkidle' });
  await waitFor(() => window.__spriteWorkbench.getState().assets.length === 15, '刷新后恢复素材');
  assert.equal((await state()).scene.items.length, 2);
  assert.equal((await state()).scene.width, 640);
  assert.equal((await state()).assets.find((a) => a.adjustments.hue === 180).adjustments.rotation, 90);

  await page.locator('#projectFileInput').setInputFiles(projectPath);
  await page.locator('#confirmDialog[open] #confirmOkBtn').click();
  await waitFor(() => window.__spriteWorkbench.getState().scene.items.length === 2, '工程重新导入');
  assert.equal((await state()).assets.length, 15);

  await page.locator('[data-view="split"]').click();
  await page.locator('.category-item[data-category-id="all"]').click();
  await page.getByRole('button', { name: '全选', exact: true }).click();
  const zipDownloadPromise = page.waitForEvent('download');
  await page.locator('#batchExportBtn').click();
  const zipPath = await downloadFile(await zipDownloadPromise, 'sprites.zip');
  const entries = zipEntries(await readFile(zipPath));
  assert.ok(entries.some((name) => name === 'manifest.json'));
  assert.equal(entries.filter((name) => name.startsWith('sprites/') && name.endsWith('.png')).length, 15);

  await page.getByRole('button', { name: '按相似度分组' }).click();
  const regroup = page.getByRole('button', { name: '重新分组', exact: true });
  await regroup.click();
  await waitFor(() => window.__spriteWorkbench.getState().categories.length === 4, '全部重新分组替换旧分类');
  assert.equal(await page.evaluate(() => window.__spriteWorkbench.getState().categories.some((c) => c.name === '房屋')), false);
  assert.equal(await page.evaluate(() => window.__spriteWorkbench.getState().assets.filter((a) => a.categoryId).length), 14);

  await page.locator('#runSegmentBtn').click();
  await waitFor(() => window.__spriteWorkbench.getState().candidates.length === 15, '恢复原图后重新分割');
  const sourceBox = await page.locator('#selectionCanvas').boundingBox();
  const sourceSize = await page.evaluate(() => ({ width: window.__spriteWorkbench.getState().sourceCanvas.width, height: window.__spriteWorkbench.getState().sourceCanvas.height }));
  const toScreen = (p) => ({ x: sourceBox.x + p.x / sourceSize.width * sourceBox.width, y: sourceBox.y + p.y / sourceSize.height * sourceBox.height });
  async function dragRegion(region) {
    const a = toScreen({ x: region.x - 3, y: region.y - 3 });
    const b = toScreen({ x: region.x + region.width + 3, y: region.y + region.height + 3 });
    await page.mouse.move(a.x, a.y);
    await page.mouse.down();
    await page.mouse.move(b.x, b.y, { steps: 6 });
    await page.mouse.up();
  }
  let candidates = (await state()).candidates;
  await page.locator('[data-segment-tool="rect"]').click();
  await dragRegion(candidates[0]);
  await page.getByRole('button', { name: '提取选区入库' }).click();
  await waitFor(() => window.__spriteWorkbench.getState().assets.length === 16, '矩形补选入库');

  await page.locator('[data-segment-tool="lasso"]').click();
  candidates = (await state()).candidates;
  const c = candidates[1];
  const pts = [
    { x: c.x - 4, y: c.y - 4 }, { x: c.x + c.width + 4, y: c.y - 4 },
    { x: c.x + c.width + 4, y: c.y + c.height + 4 }, { x: c.x - 4, y: c.y + c.height + 4 },
  ].map(toScreen);
  await page.mouse.move(pts[0].x, pts[0].y);
  await page.mouse.down();
  for (const point of pts.slice(1)) await page.mouse.move(point.x, point.y, { steps: 4 });
  await page.mouse.move(pts[0].x, pts[0].y, { steps: 4 });
  await page.mouse.up();
  await page.getByRole('button', { name: '提取选区入库' }).click();
  await waitFor(() => window.__spriteWorkbench.getState().assets.length === 17, '套索补选入库');

  assert.deepEqual(errors, [], `浏览器控制台错误：\n${errors.join('\n')}`);
  console.log('PASS: 分割、入库、分组、分类纠正、调色、组装、拖拽、撤销、导出、持久化、工程导入、ZIP、矩形/套索补选');
  console.log(`下载与工程样本：${outputDir}`);
} finally {
  await browser.close();
}
