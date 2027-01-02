const assert = require('node:assert/strict');
const path = require('node:path');
const fs = require('node:fs/promises');
const vscode = require('vscode');

exports.run = async function () {
  const folder = process.env.HYDROGEN_EDITOR_TEST_DIR;
  const file = path.join(folder, 'diagnostic-test.z');
  await fs.writeFile(file, '# Editor test\nLet amount be 7.\nPrint amount * 6');
  const config = vscode.workspace.getConfiguration('hydrogen');
  await config.update('serverPath', process.env.HYDROGEN_EDITOR_LSP, vscode.ConfigurationTarget.Global);
  await config.update('compilerPath', process.env.HYDROGEN_EDITOR_COMPILER, vscode.ConfigurationTarget.Global);
  const doc = await vscode.workspace.openTextDocument(file);
  assert.equal(doc.languageId, 'hydrogen');
  await vscode.window.showTextDocument(doc);
  const extension = vscode.extensions.getExtension('hydrogen.hydrogen');
  assert(extension);
  await extension.activate();
  async function waitFor(predicate, label) {
    const deadline = Date.now() + 20000;
    while (Date.now() < deadline) {
      if (predicate()) return;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
    throw new Error(`Timed out: ${label}`);
  }
  await waitFor(() => vscode.languages.getDiagnostics(doc.uri).some(d => String(d.code) === 'Z1001'), 'missing-period diagnostic');
  const diagnostic = vscode.languages.getDiagnostics(doc.uri).find(d => String(d.code) === 'Z1001');
  assert.equal(diagnostic.range.start.line, 2);
  assert.equal(diagnostic.range.start.character, 16);
  const edit = new vscode.WorkspaceEdit();
  edit.insert(doc.uri, doc.positionAt(doc.getText().length), '.');
  await vscode.workspace.applyEdit(edit);
  await waitFor(() => vscode.languages.getDiagnostics(doc.uri).length === 0, 'diagnostics clear after unsaved correction');
  await doc.save();
  const site = new vscode.Position(2, 8);
  const refs = await vscode.commands.executeCommand('vscode.executeReferenceProvider', doc.uri, site);
  assert.equal(refs.length, 2);
  const rename = await vscode.commands.executeCommand('vscode.executeDocumentRenameProvider', doc.uri, site, 'total');
  assert.equal(rename.get(doc.uri).length, 2);
  const choices = await vscode.commands.executeCommand('vscode.executeCompletionItemProvider', doc.uri, site);
  assert(choices.items.some(item => item.label === 'amount'));
  const recordFile = path.join(folder, 'fields.z');
  await fs.writeFile(recordFile, 'Structure Person with name, age.\nLet person be new Person with "Ada", 4.\nPrint field na of person.');
  const record = await vscode.workspace.openTextDocument(recordFile);
  await vscode.window.showTextDocument(record);
  const fields = await vscode.commands.executeCommand('vscode.executeCompletionItemProvider', record.uri, new vscode.Position(2, 14));
  assert.deepEqual(fields.items.map(item => item.label).sort(), ['age', 'name']);
  await vscode.window.showTextDocument(doc);
  const manifest = extension.packageJSON;
  assert.deepEqual(manifest.contributes.languages[0].aliases, ['Hydrogen']);
  assert.equal(manifest.contributes.languages[0].icon.dark, './icons/red-h.svg');
  const finished = new Promise((resolve, reject) => {
    const timer = setTimeout(() => { listener.dispose(); reject(new Error('Run Hydrogen task timed out')); }, 20000);
    const listener = vscode.tasks.onDidEndTaskProcess(event => {
      if (event.execution.task.definition.type === 'hydrogen') {
        clearTimeout(timer); listener.dispose(); resolve(event.exitCode);
      }
    });
  });
  await vscode.commands.executeCommand('hydrogen.run');
  assert.equal(await finished, 0);
  await fs.writeFile(path.join(folder, 'result.json'), JSON.stringify({ language: doc.languageId, code: 'Z1001', column: 16, clearedAfterEdit: true, iconContribution: true, runTaskExitCode: 0 }, null, 2));
  console.log('Hydrogen extension-host acceptance passed');
};
