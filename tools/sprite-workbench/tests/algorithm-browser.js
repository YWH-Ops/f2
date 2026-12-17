import { createCanvas, imageDataFromCanvas } from '../src/image-utils.js';
import { segmentImage, extractManualRegions } from '../src/segmentation.js';
import { extractFeatures, groupBySimilarity } from '../src/similarity.js';
import { createZip } from '../src/zip.js';
import { runSegmentationTests } from './segmentation.test.mjs';

const output = document.querySelector('#output');
try {
  const results = await runSegmentationTests({
    createCanvas, segmentImage, extractManualRegions, imageDataFromCanvas,
    extractFeatures, groupBySimilarity, createZip,
  });
  output.textContent = results.map((result) => `${result.status} ${result.name}`).join('\n') + `\n${results.length} passed`;
  document.title = 'PASS';
} catch (error) {
  output.textContent = `FAIL ${error.stack || error.message}`;
  document.title = 'FAIL';
}
