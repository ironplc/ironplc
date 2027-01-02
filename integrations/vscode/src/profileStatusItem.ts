import * as vscode from 'vscode';
import { LanguageClient, State } from 'vscode-languageclient/node';
import { ActiveProfile, describeProfile } from './profileStatus';

/**
 * Shows the profile the language server checks the project with in the status
 * bar while the server runs. Selecting it opens the project's configuration
 * file, when it has one.
 *
 * Opening a manifest can load a project, and with it another profile, so the
 * item asks again when the active editor changes.
 */
export function registerProfileStatusItem(
  context: vscode.ExtensionContext,
  client: LanguageClient,
): void {
  const item = vscode.window.createStatusBarItem(
    'ironplc.profile',
    vscode.StatusBarAlignment.Right,
    99
  );
  item.name = 'IronPLC Profile';
  context.subscriptions.push(item);

  const update = () => {
    if (!client.isRunning()) {
      item.hide();
      return;
    }
    client.sendRequest<ActiveProfile>('ironplc/profile').then((active) => {
      const status = describeProfile(active);
      item.text = status.text;
      item.tooltip = status.tooltip;
      item.command = active.configurationFile
        ? {
            title: 'Open the project\'s IronPLC configuration',
            command: 'vscode.open',
            arguments: [vscode.Uri.parse(active.configurationFile)],
          }
        : undefined;
      item.show();
    }, (err) => {
      console.error('Extension "ironplc" cannot read the active profile:', err);
    });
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
