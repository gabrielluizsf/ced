// Extensão de exemplo em chinês (só para os testes; não vai embutida no Ced).
const commit = 'fix: ' + '\u4fee\u590d\u767b\u5f55\u9519\u8bef';
const file = ['\u62a5\u544a', 'txt'].join('.');
const n = 3;

ced.ui.registerPanel({
  id: 'main',
  title: '示例',
  render: () => ced.col([
    ced.button('打开文件夹', '打开文件夹'),
    ced.button('删除分支', 'del', { confirm: '确定要删除吗？' }),
    ced.text(`已提交 ${n} 个文件`),
    ced.item({ title: commit, detail: file }),
    ced.code('打开文件夹'),
  ]),
});
