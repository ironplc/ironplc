import { execFileSync } from 'child_process';
import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';
import { downloadAndUnzipVSCode } from '@vscode/test-electron';
import { BYTECODE, Installation, Picture, PICTURES, takePicture } from './captureScreenshots';

const EXTENSION = path.resolve(__dirname, '../..');
const REPOSITORY = path.resolve(EXTENSION, '../..');
const COMPILER_DIR = path.join(REPOSITORY, 'compiler/target/debug');

const PICTURES_DIR = path.join(REPOSITORY, 'docs/images/screenshots');

/** The picture that both READMEs show, and the folders of their copies. */
const README_PICTURE = 'quickstart-animation';
const README_DIRS = [path.join(REPOSITORY, 'images'), path.join(EXTENSION, 'images')];

/** Where to look when a picture could not be taken. */
function failurePath({ name }: Picture): string {
  return path.join(__dirname, `${name}-failed.png`);
}

/** Takes a picture and writes it to where the repository has it. */
async function update(picture: Picture, installation: Installation): Promise<void> {
  const workDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ironplc-screenshots-'));
  try {
    const png = await takePicture(picture, installation, workDir, failurePath(picture));
    for (const folder of [PICTURES_DIR, ...picture.name === README_PICTURE ? README_DIRS : []]) {
      const file = path.join(folder, `${picture.name}.png`);
      fs.writeFileSync(file, png);
      console.log(`Wrote ${path.relative(REPOSITORY, file)}`);
    }
  }
  finally {
    fs.rmSync(workDir, { recursive: true, force: true });
  }
}

function messageOf(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/** Takes the pictures that the command names, or all of them. */
async function main(names: string[]): Promise<void> {
  const all = PICTURES.map(({ name }) => name);
  const unknown = names.filter(name => !all.includes(name));
  if (unknown.length > 0) {
    throw new Error(`There is no picture ${unknown.join(', ')}. The pictures are:\n  ${all.join('\n  ')}`);
  }

  const compiler = path.join(COMPILER_DIR, 'ironplcc');
  execFileSync(compiler, ['compile', BYTECODE.source, '--output', BYTECODE.compiled], { stdio: 'inherit' });
  const vscodePath = await downloadAndUnzipVSCode('stable');

  const failed: string[] = [];
  for (const picture of PICTURES.filter(({ name }) => names.length === 0 || names.includes(name))) {
    try {
      await update(picture, { vscodePath, extensionPath: EXTENSION, compilerDir: COMPILER_DIR });
    }
    catch (err) {
      console.error(`Could not take ${picture.name}, see ${failurePath(picture)}: ${messageOf(err)}`);
      failed.push(picture.name);
    }
  }
  if (failed.length > 0) {
    throw new Error(`The repository keeps the old pictures of ${failed.join(', ')}.`);
  }
}

main(process.argv.slice(2)).catch((err) => {
  console.error(messageOf(err));
  process.exit(1);
});
