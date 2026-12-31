import { randomBytes } from 'crypto';
import * as vscode from 'vscode';
import { VariableHistoryModel } from './variableHistoryModel';
import { PageMessage, variableHistoryPage } from './variableHistoryPage';
import { VariableHistorySource } from './variableHistoryRequests';

/**
 * The view whose tab is named *Variables History*: shows the page while VS Code
 * shows the view, and passes messages between the page and the model.
 */
export class VariableHistoryView implements vscode.WebviewViewProvider {
  public static readonly viewType = 'ironplc.variableHistory';

  readonly model = new VariableHistoryModel((update) => {
    void this.webview?.postMessage(update);
  });

  private webview: vscode.Webview | undefined;

  constructor(private readonly extensionUri: vscode.Uri) {}

  public static register(context: vscode.ExtensionContext): VariableHistoryView {
    const view = new VariableHistoryView(context.extensionUri);
    context.subscriptions.push(
      vscode.window.registerWebviewViewProvider(VariableHistoryView.viewType, view),
      vscode.commands.registerCommand('ironplc.showVariablesHistory', () => view.reveal()),
    );
    return view;
  }

  /**
   * Shows the program `name`, which `source` answers for, from now on.
   *
   * The first program makes the view appear in the panel. Before it there is
   * nothing to show, so package.json hides the view.
   */
  async follow(name: string, source: VariableHistorySource): Promise<void> {
    this.model.follow(name, source);
    await vscode.commands.executeCommand('setContext', 'ironplc.programHasRun', true);
  }

  /** Brings the view to the front. */
  async reveal(options?: { preserveFocus: boolean }): Promise<void> {
    await vscode.commands.executeCommand(`${VariableHistoryView.viewType}.focus`, options);
  }

  resolveWebviewView(view: vscode.WebviewView): void {
    const { webview } = view;
    const files = vscode.Uri.joinPath(this.extensionUri, 'out', 'webview');
    const uriOf = (file: string) => webview.asWebviewUri(vscode.Uri.joinPath(files, file)).toString();

    this.webview = webview;
    webview.options = { enableScripts: true, localResourceRoots: [files] };
    webview.onDidReceiveMessage((message: PageMessage) => this.receive(webview, message));
    view.onDidChangeVisibility(() => {
      // VS Code discards the page of a hidden view, so no row is on screen. A
      // new page reports its rows itself.
      if (!view.visible) {
        this.setOnScreen([]);
      }
    });
    view.onDidDispose(() => {
      this.webview = undefined;
    });
    webview.html = variableHistoryPage({
      scriptUri: uriOf('variableHistory.js'),
      styleUri: uriOf('variableHistory.css'),
      styleSource: webview.cspSource,
      nonce: randomBytes(16).toString('hex'),
    });
  }

  private receive(webview: vscode.Webview, message: PageMessage): void {
    if (message.type === 'ready') {
      const everything = this.model.everything();
      if (everything) {
        void webview.postMessage(everything);
      }
    }
    else {
      this.setOnScreen(message.evaluateNames);
    }
  }

  private setOnScreen(evaluateNames: string[]): void {
    this.model.setOnScreen(evaluateNames).catch((err) => {
      console.error('Could not read the values of the variables on screen:', err);
    });
  }
}
