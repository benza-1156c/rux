const vscode = require("vscode");
const { FIELDS, seoMacroContext } = require("./context");

function activate(context) {
  const provider = vscode.languages.registerCompletionItemProvider(
    { language: "rust" },
    {
      provideCompletionItems(document, position) {
        const text = document.getText();
        const offset = document.offsetAt(position);
        if (!seoMacroContext(text, offset)) return undefined;

        const range = new vscode.Range(position, position);
        return FIELDS.map(([field, description], index) => {
          const item = new vscode.CompletionItem(
            field,
            vscode.CompletionItemKind.Field
          );
          item.insertText = new vscode.SnippetString(`${field}: "$1",`);
          item.detail = "Rux SEO field";
          item.documentation = description;
          item.range = range;
          item.sortText = String(index).padStart(2, "0");
          return item;
        });
      },
    },
    "{",
    ","
  );

  context.subscriptions.push(provider);
}

function deactivate() {}

module.exports = { activate, deactivate };
