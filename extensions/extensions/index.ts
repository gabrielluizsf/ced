/// <reference path="../ced.d.ts" />
// O Ced desenha esta tela: instalar e remover não fazem parte do que uma extensão pode pedir.
ced.ui.registerPanel({
  id: 'main', title: 'Extensions', get tooltip() { return ced.i18n.t('Extensions'); }, icon: 'icon.svg', place: 'tab',
  render() { return ced.col([]); },
});
