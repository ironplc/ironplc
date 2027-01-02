/** What the page of the Variable History view tells the extension. The
 *  extension answers with `ViewUpdate`s. */
export type PageMessage =
  /** The page is loaded, shows nothing yet and waits for all there is. */
  | { type: 'ready' }
  /** The rows on screen are now these. */
  | { type: 'onScreen'; evaluateNames: string[] };

/** Where the page gets its files from. */
export interface PageFiles {
  scriptUri: string;
  styleUri: string;
  /** The source of the style, for the content security policy. */
  styleSource: string;
  /** Lets only this page's script run. Different for every page. */
  nonce: string;
}

/**
 * The page of the Variable History view before its script fills it.
 *
 * It holds nothing that comes from a program, and its policy allows the two
 * files of the extension only (specs/design/variable-history.md §5.3).
 */
export function variableHistoryPage({ scriptUri, styleUri, styleSource, nonce }: PageFiles): string {
  return `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src ${styleSource}; script-src 'nonce-${nonce}';">
  <title>Variables History</title>
  <link rel="stylesheet" href="${styleUri}">
</head>
<body>
  <p id="hint">Run or debug a program to see its variables.</p>
  <header hidden>
    <span id="program"></span>
    <span id="state"></span>
    <span id="coverage"></span>
    <p id="error"></p>
  </header>
  <main>
    <table hidden>
      <thead>
        <tr>
          <th scope="col">Variable</th>
          <th scope="col">Value</th>
          <th scope="col" id="historyColumn">History</th>
        </tr>
      </thead>
      <tbody></tbody>
    </table>
    <p id="notStopped" hidden>The variables appear when the program stops, such as at a breakpoint.</p>
  </main>
  <script nonce="${nonce}" src="${scriptUri}"></script>
</body>
</html>`;
}
