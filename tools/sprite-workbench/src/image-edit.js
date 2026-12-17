import { clamp, createCanvas } from './image-utils.js';

export const DEFAULT_ADJUSTMENTS = Object.freeze({
  hue: 0,
  saturation: 100,
  brightness: 100,
  contrast: 100,
  tint: '',
  tintStrength: 35,
  flipX: false,
  flipY: false,
  rotation: 0,
  scaleX: 100,
  scaleY: 100,
});

export function normalizeAdjustments(value = {}) {
  return {
    ...DEFAULT_ADJUSTMENTS,
    ...value,
    hue: clamp(Number(value.hue ?? 0), -180, 180),
    saturation: clamp(Number(value.saturation ?? 100), 0, 250),
    brightness: clamp(Number(value.brightness ?? 100), 20, 220),
    contrast: clamp(Number(value.contrast ?? 100), 20, 220),
    tintStrength: clamp(Number(value.tintStrength ?? 35), 0, 100),
    rotation: clamp(Number(value.rotation ?? 0), -180, 180),
    scaleX: clamp(Number(value.scaleX ?? 100), 10, 400),
    scaleY: clamp(Number(value.scaleY ?? 100), 10, 400),
    flipX: Boolean(value.flipX),
    flipY: Boolean(value.flipY),
    tint: /^#[0-9a-f]{6}$/i.test(value.tint || '') ? value.tint : '',
  };
}

export function adjustmentsAreDefault(adjustments) {
  return JSON.stringify(normalizeAdjustments(adjustments)) === JSON.stringify(DEFAULT_ADJUSTMENTS);
}

export function renderAssetImage(image, rawAdjustments) {
  const a = normalizeAdjustments(rawAdjustments);
  const baseWidth = Math.max(1, Math.round(image.naturalWidth || image.width));
  const baseHeight = Math.max(1, Math.round(image.naturalHeight || image.height));
  const width = Math.max(1, Math.round(baseWidth * a.scaleX / 100));
  const height = Math.max(1, Math.round(baseHeight * a.scaleY / 100));
  const base = createCanvas(width, height);
  const baseCtx = base.getContext('2d', { willReadFrequently: true });
  baseCtx.imageSmoothingEnabled = true;
  baseCtx.imageSmoothingQuality = 'high';
  baseCtx.filter = `hue-rotate(${a.hue}deg) saturate(${a.saturation}%) brightness(${a.brightness}%) contrast(${a.contrast}%)`;
  baseCtx.drawImage(image, 0, 0, width, height);
  baseCtx.filter = 'none';
  if (a.tint && a.tintStrength > 0) {
    baseCtx.globalCompositeOperation = 'source-atop';
    baseCtx.globalAlpha = a.tintStrength / 100;
    baseCtx.fillStyle = a.tint;
    baseCtx.fillRect(0, 0, width, height);
    baseCtx.globalAlpha = 1;
    baseCtx.globalCompositeOperation = 'source-over';
  }
  const radians = a.rotation * Math.PI / 180;
  const cos = Math.abs(Math.cos(radians));
  const sin = Math.abs(Math.sin(radians));
  const outputWidth = Math.max(1, Math.ceil(width * cos + height * sin));
  const outputHeight = Math.max(1, Math.ceil(width * sin + height * cos));
  const output = createCanvas(outputWidth, outputHeight);
  const ctx = output.getContext('2d');
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  ctx.translate(outputWidth / 2, outputHeight / 2);
  ctx.rotate(radians);
  ctx.scale(a.flipX ? -1 : 1, a.flipY ? -1 : 1);
  ctx.drawImage(base, -width / 2, -height / 2, width, height);
  return output;
}

export function renderSceneItemCanvas(assetCanvas, item) {
  const width = Math.max(1, Math.round(assetCanvas.width * item.scale));
  const height = Math.max(1, Math.round(assetCanvas.height * item.scale));
  if (width === assetCanvas.width && height === assetCanvas.height && !item.rotation) return assetCanvas;
  const radians = (item.rotation || 0) * Math.PI / 180;
  const cos = Math.abs(Math.cos(radians));
  const sin = Math.abs(Math.sin(radians));
  const outputWidth = Math.max(1, Math.ceil(width * cos + height * sin));
  const outputHeight = Math.max(1, Math.ceil(width * sin + height * cos));
  const canvas = createCanvas(outputWidth, outputHeight);
  const ctx = canvas.getContext('2d');
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  ctx.translate(outputWidth / 2, outputHeight / 2);
  ctx.rotate(radians);
  ctx.drawImage(assetCanvas, -width / 2, -height / 2, width, height);
  return canvas;
}
