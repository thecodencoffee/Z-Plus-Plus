const vscode = require('vscode');
const fs = require('node:fs');
const path = require('node:path');
const { LanguageClient } = require('vscode-languageclient/node');
let client;

function toolPath(configured, defaultName) {
  // Existing editor processes may have an older PATH after a per-user install.
  if (configured === defaultName && process.platform === 'win32' && process.env.LOCALAPPDATA) {
    const installed = path.join(process.env.LOCALAPPDATA, 'Programs', 'Hydrogen', `${defaultName}.exe`);
    if (fs.existsSync(installed)) return installed;
  }
  return configured;
}

async function activate(context) {
  const config = vscode.workspace.getConfiguration('hydrogen');
  client = new LanguageClient('hydrogen', 'Hydrogen',
    { command: toolPath(config.get('serverPath'), 'hydrogen-lsp'), args: [] },
    { documentSelector: [{ scheme: 'file', language: 'hydrogen' }],
      synchronize: { fileEvents: vscode.workspace.createFileSystemWatcher('**/*.z') } });
  context.subscriptions.push(client);
  context.subscriptions.push(vscode.commands.registerCommand('hydrogen.run', async () => {
    const editor = vscode.window.activeTextEditor;
    if (!editor || editor.document.languageId !== 'hydrogen') {
      vscode.window.showErrorMessage('Open a Hydrogen .z file first.');
      return;
    }
    if (!(await editor.document.save())) return;
    const task = new vscode.Task({ type: 'hydrogen' }, vscode.TaskScope.Workspace,
      'Run Hydrogen File', 'Hydrogen', new vscode.ProcessExecution(
        toolPath(vscode.workspace.getConfiguration('hydrogen').get('compilerPath'), 'hydrogen'),
        [editor.document.uri.fsPath]));
    await vscode.tasks.executeTask(task);
  }));
  await client.start();
}

async function deactivate() { if (client) await client.stop(); }
module.exports = { activate, deactivate };
