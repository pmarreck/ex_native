import {Worker, parentPort, workerData} from 'node:worker_threads';
import {runThread} from '../static/rustc-thread.js';

if (parentPort) runThread(workerData, message => parentPort.postMessage(message));

export function nodeThread(message, receive, fail) {
  const worker = new Worker(new URL(import.meta.url), {workerData: message});
  worker.on('message', receive);
  worker.on('error', fail);
  return () => worker.terminate();
}
