const DB_NAME = 'f2-sprite-workbench';
const DB_VERSION = 1;
const STATE_ID = 'workspace';
const SOURCE_ID = 'source';

let dbPromise;

function openDatabase() {
  if (dbPromise) return dbPromise;
  dbPromise = new Promise((resolve, reject) => {
    const request = indexedDB.open(DB_NAME, DB_VERSION);
    request.onupgradeneeded = () => {
      const db = request.result;
      if (!db.objectStoreNames.contains('assets')) {
        const store = db.createObjectStore('assets', { keyPath: 'id' });
        store.createIndex('categoryId', 'categoryId', { unique: false });
        store.createIndex('createdAt', 'createdAt', { unique: false });
      }
      if (!db.objectStoreNames.contains('state')) db.createObjectStore('state', { keyPath: 'id' });
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error || new Error('无法打开本地素材库。'));
    request.onblocked = () => reject(new Error('本地数据库被其他标签页占用，请关闭旧标签页后重试。'));
  });
  return dbPromise;
}

async function transaction(storeName, mode, operation) {
  const db = await openDatabase();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(storeName, mode);
    const store = tx.objectStore(storeName);
    let result;
    try {
      result = operation(store);
    } catch (error) {
      reject(error);
      return;
    }
    tx.oncomplete = () => resolve(result?.result ?? result);
    tx.onerror = () => reject(tx.error || new Error('本地存储失败。'));
    tx.onabort = () => reject(tx.error || new Error('本地存储操作已中止。'));
  });
}

export async function saveAsset(asset) {
  const db = await openDatabase();
  return new Promise((resolve, reject) => {
    const tx = db.transaction('assets', 'readwrite');
    tx.objectStore('assets').put(asset);
    tx.oncomplete = resolve;
    tx.onerror = () => reject(tx.error);
  });
}

export async function saveAssets(assets) {
  const db = await openDatabase();
  return new Promise((resolve, reject) => {
    const tx = db.transaction('assets', 'readwrite');
    const store = tx.objectStore('assets');
    for (const asset of assets) store.put(asset);
    tx.oncomplete = resolve;
    tx.onerror = () => reject(tx.error);
  });
}

export async function getAllAssets() {
  const db = await openDatabase();
  return new Promise((resolve, reject) => {
    const tx = db.transaction('assets', 'readonly');
    const request = tx.objectStore('assets').getAll();
    request.onsuccess = () => resolve(request.result || []);
    request.onerror = () => reject(request.error);
  });
}

export async function deleteAssetRecord(id) {
  const db = await openDatabase();
  return new Promise((resolve, reject) => {
    const tx = db.transaction('assets', 'readwrite');
    tx.objectStore('assets').delete(id);
    tx.oncomplete = resolve;
    tx.onerror = () => reject(tx.error);
  });
}

export async function clearAssets() {
  const db = await openDatabase();
  return new Promise((resolve, reject) => {
    const tx = db.transaction('assets', 'readwrite');
    tx.objectStore('assets').clear();
    tx.oncomplete = resolve;
    tx.onerror = () => reject(tx.error);
  });
}

export async function saveWorkspace(patch) {
  return transaction('state', 'readwrite', (store) => store.put({ id: STATE_ID, ...patch }));
}

export async function loadWorkspace() {
  const db = await openDatabase();
  return new Promise((resolve, reject) => {
    const tx = db.transaction('state', 'readonly');
    const request = tx.objectStore('state').get(STATE_ID);
    request.onsuccess = () => resolve(request.result || null);
    request.onerror = () => reject(request.error);
  });
}

export async function saveSource(source) {
  return transaction('state', 'readwrite', (store) => store.put({ id: SOURCE_ID, ...source }));
}

export async function loadSource() {
  const db = await openDatabase();
  return new Promise((resolve, reject) => {
    const tx = db.transaction('state', 'readonly');
    const request = tx.objectStore('state').get(SOURCE_ID);
    request.onsuccess = () => resolve(request.result || null);
    request.onerror = () => reject(request.error);
  });
}

export async function replaceProjectRecords(assets, workspace, source) {
  const db = await openDatabase();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(['assets', 'state'], 'readwrite');
    tx.objectStore('assets').clear();
    const assetStore = tx.objectStore('assets');
    for (const asset of assets) assetStore.put(asset);
    const stateStore = tx.objectStore('state');
    stateStore.put({ id: STATE_ID, ...workspace });
    if (source?.dataUrl) stateStore.put({ id: SOURCE_ID, ...source });
    else stateStore.delete(SOURCE_ID);
    tx.oncomplete = resolve;
    tx.onerror = () => reject(tx.error || new Error('导入工程失败。'));
    tx.onabort = () => reject(tx.error || new Error('导入工程已回滚。'));
  });
}

export async function estimateStorage() {
  if (!navigator.storage?.estimate) return null;
  try {
    return await navigator.storage.estimate();
  } catch {
    return null;
  }
}
