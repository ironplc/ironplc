import * as path from 'path';

import { downloadAndUnzipVSCode, runTests } from '@vscode/test-electron';

const DOWNLOAD_ATTEMPTS = 4;
const DOWNLOAD_RETRY_DELAY_MS = 10_000;

// Downloads VS Code, retrying on failure. test-electron retries the download
// itself but not the version lookup that precedes it, so a brief network
// failure reaching the VS Code update service would otherwise fail the build.
// Only the download is retried: a test failure must still fail the run.
async function downloadVSCode(extensionDevelopmentPath: string): Promise<string> {
  for (let attempt = 1; ; attempt++) {
    try {
      return await downloadAndUnzipVSCode({ extensionDevelopmentPath });
    }
    catch (err) {
      if (attempt >= DOWNLOAD_ATTEMPTS) {
        throw err;
      }
      console.warn(`Downloading VS Code failed (attempt ${attempt} of ${DOWNLOAD_ATTEMPTS}), retrying`, err);
      await new Promise(resolve => setTimeout(resolve, DOWNLOAD_RETRY_DELAY_MS * attempt));
    }
  }
}

async function main() {
  try {
    // The folder containing the Extension Manifest package.json
    // Passed to `--extensionDevelopmentPath`
    const extensionDevelopmentPath = path.resolve(__dirname, '../../../');

    // The path to test runner
    // Passed to --extensionTestsPath
    const extensionTestsPath = path.resolve(__dirname, './suite/index');

    // Download VS Code, unzip it and run the integration test
    const vscodeExecutablePath = await downloadVSCode(extensionDevelopmentPath);
    await runTests({ vscodeExecutablePath, extensionDevelopmentPath, extensionTestsPath });
  }
  catch (err) {
    console.error('Failed to run tests', err);
    process.exit(1);
  }
}

main();
