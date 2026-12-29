import * as vscode from 'vscode';
import { LanguageClient, State } from 'vscode-languageclient/node';
import { FileStatusResult, FileStatusTracker } from './fileStatusLogic';

/**
 * Shows a status bar item while the active file is a TwinCAT file IronPLC does
 * not check, because the loaded project does not list it. It is not a
 * diagnostic: the file has no problem (see
 * `specs/design/twincat-project-discovery.md`).
 */
export function registerFileStatusItem(
  context: vscode.ExtensionContext,
  client: LanguageClient,
): void {
  const item = vscode.window.createStatusBarItem(
    'ironplc.fileStatus',
    vscode.StatusBarAlignment.Right,
    100
  );
  item.name = 'IronPLC File Status';
  item.backgroundColor = new vscode.ThemeColor('statusBarItem.warningBackground');
  context.subscriptions.push(item);

  const tracker = new FileStatusTracker(
    uri => client.sendRequest<FileStatusResult>('ironplc/fileStatus', { uri }),
    (display) => {
      if (display) {
        item.text = display.text;
        item.tooltip = display.tooltip;
        item.show();
      }
      else {
        item.hide();
      }
    },
  );

  const update = () => {
    const document = vscode.window.activeTextEditor?.document;
    const askable = client.isRunning() && document?.uri.scheme === 'file';
    void tracker.update(askable ? client.code2ProtocolConverter.asUri(document.uri) : undefined);
  };

  context.subscriptions.push(
    vscode.window.onDidChangeActiveTextEditor(update),
    client.onDidChangeState((change) => {
      if (change.newState !== State.Starting) {
        update();
      }
    }),
  );
}
