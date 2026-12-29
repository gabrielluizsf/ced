# Ced — Makefile (Linux e Windows). Precisa só de `make` e `cargo`.
#   make            compila (release)
#   make run        compila e abre o editor
#   make install    instala para o seu usuário (sem sudo/admin) e registra o Ced na busca do sistema
#   make uninstall  remove
#   make test       roda os testes
#
# Linux:   instala em ~/.local (mude com PREFIX=/outro/lugar): binário, ícone e ced.desktop
# Windows: instala em %LOCALAPPDATA%\Programs\Ced e cria o atalho "Ced" no Menu Iniciar
#
# (o prefixo ">" nas linhas de comando evita depender de TAB ao copiar e colar)
.RECIPEPREFIX = >
CARGO ?= cargo

.PHONY: all build run test install uninstall clean

all: build

build:
> $(CARGO) build --release

run:
> $(CARGO) run --release

test:
> $(CARGO) test --locked

install:
> $(CARGO) run --release -- --install

uninstall:
> $(CARGO) run --release -- --uninstall

clean:
> $(CARGO) clean
