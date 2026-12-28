// Decides what the status bar says about a file IronPLC does not check.
//
// Kept free of any `vscode` import so it can be unit-tested directly.

/** The answer to the language server's `ironplc/fileStatus` request. */
export interface FileStatusResult {
  status?: string;
}

/** What the status bar item shows. */
export interface FileStatusDisplay {
  text: string;
  tooltip: string;
}

/**
 * The status bar item for the server's answer, or `undefined` when the file
 * is checked and there is nothing to say.
 */
export function fileStatusDisplay(result: FileStatusResult): FileStatusDisplay | undefined {
  switch (result.status) {
    case 'outsideProject':
      return {
        text: '$(warning) Not in TwinCAT project',
        tooltip: 'IronPLC does not check this file because the loaded TwinCAT project does not list it. '
          + 'To check it, add it to the project, or open the folder that holds the .sln or .plcproj of its project.',
      };
    case 'noProject':
      return {
        text: '$(warning) No TwinCAT project',
        tooltip: 'IronPLC does not check this file because no TwinCAT project is loaded. '
          + 'Open the folder that holds the project\'s .sln or .plcproj, or open that file. '
          + 'If you already have, the Problems panel says why the project did not load.',
      };
    default:
      return undefined;
  }
}

/** Asks the language server for the status of the file at `uri`. */
export type FileStatusRequest = (uri: string) => Promise<FileStatusResult>;

/**
 * Keeps the display in step with the active file.
 *
 * Answers arrive after the user may have moved to another file, so only the
 * answer to the latest question is shown.
 */
export class FileStatusTracker {
  private latest = 0;

  constructor(
    private readonly request: FileStatusRequest,
    private readonly show: (display: FileStatusDisplay | undefined) => void,
  ) {}

  /** Shows the status of the file at `uri`, or nothing without a file. */
  async update(uri: string | undefined): Promise<void> {
    const question = ++this.latest;
    this.show(undefined);
    if (uri === undefined) {
      return;
    }
    let display: FileStatusDisplay | undefined;
    try {
      display = fileStatusDisplay(await this.request(uri));
    }
    catch {
      // The server stopped or is restarting. It has checked nothing, but why
      // is reported where the server's own failures are.
      return;
    }
    if (question === this.latest) {
      this.show(display);
    }
  }
}
