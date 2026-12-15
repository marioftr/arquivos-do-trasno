# Pautas ao engadir ou cambiar algo

Lista curta para pasar antes de dar unha mellora por feita. Cada punto ten un exemplo ou unha comprobación; o que se pode automatizar
xa o comproba `npm run check:copy`.

## Texto
1. **Quen fala.** A primeira persoa («Non puiden…», «Gardei…») é só do trasno, nas mensaxes, avisos e erros do momento.
   Todo o que está fixo na pantalla (Axustes, Novidades, «i», avisos de grupo, privacidade, termos) é impersoal.
   Non «Só descargo ficheiros asinados», senón «Só se instalan ficheiros asinados».
2. **Sen recheo.** Nada que o usuario xa dea por sabido (que o orixinal non se toca, que é local, canto tarda).
3. **Numerais.** `{n} {n:ficheiro|ficheiros}`; nunca «1 ficheiros».
4. **Novidades** (`src/lib/changelog.ts`): unha liña por función, de ata 90 caracteres, que di *que* se pode facer e non *como*;
   sen listas de formatos, exemplos nin detalles internos; máximo 6 liñas; arranxos pequenos nunha soa liña. 
5. Todo texto novo leva a súa tradución (`npm run check:i18n`) e respecta [texto.md](texto.md).

## Interface
6. **Orde das pestanas.** Converter sempre primeiro, Comprimir antes de Extraer; despois as demais tarefas e despois os metadatos (Metadatos, Etiquetas) e
   **«Información» sempre a última**. O mesmo orde en todos os tipos de ficheiro.
7. **Elixir entre varias cousas** (páxinas, imaxes, pistas): lista con miniaturas ou nomes e «Todas» / «Ningunha»; nunca «todo ou nada».
   Se algo hai que decidir (unir recodificando, perfil, formato), decide a persoa: nada fixo sen opción nin «Personalizado».
8. **Visores**: ampliar ou axustar o tamaño, teclado (as accións de `keymap.ts`) e beiras ou botóns grandes; as frechas pequenas soas non valen.
9. O botón verde principal non leva icona; un só trasno en pantalla; nada de píldoras nin resaltes decorativos.

## Cada cambio
10. **App primeiro, web despois** (as ferramentas comúns). Se non vai á web, quedar en `docs/ferramentas.md` como «só na app».
11. **Non se rexeita ningún ficheiro** por política (DRM, formato raro…): se algo non se pode ler, a app di por que e o resto segue funcionando.
12. **Probas**: unha proba do motor por cada función nova (`cargo test -p trasno-engine`) e, se hai interface, un escenario e2e
    (`npm run e2e -- <escenario>`). Lembrar que un cambio de interface só se dá por bo cando se viu funcionar na app real.
13. **Documentación**: `docs/ferramentas.md` ao día.
14. **Antes de pechar**: `npm run typecheck`, `npm run check:i18n`, `npm run check:copy`, `cargo test -p trasno-engine`.
15. **Commit** só cando se pide; despois do push, despregar a web. A etiqueta `v*` publica o instalador: só se se pide subir versión.

## Se hai unha corrección
Se o usuario corrixe o mesmo tipo de cousa dúas veces, non se arranxa só esa instancia: engádese aquí (ou a `check:copy`) para que
a seguinte vez falle soa.
