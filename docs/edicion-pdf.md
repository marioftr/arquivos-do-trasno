# Editar o texto dun PDF

Proceso seguido para editar texto directamente no PDF (pestana **Editar texto**), e o que hai que repetir cada vez que se toque.

## Como funciona

1. **Escoller.** Un clic nun texto escolle a súa liña; arrastrar marca unha zona (varias liñas, parte dunha liña ou, nunha dixitalización, un oco sen texto). O visor le o texto con pdf.js (`src/lib/pdfText.ts`) e `src/lib/pdfEdit.ts` adiviña letra, tamaño, cor e fondo.
2. **Proba.** Mentres se edita, o motor fai un ensaio (`pdf_edit_probe`, só lectura) e devolve as letras que desaparecerían de verdade, se a páxina se pode limpar e se hai unha imaxe baixo a zona. O visor pinta esa pegada e a vista previa do texto novo.
3. **Gardar.** `pdf_edit_text` (`crates/trasno-engine/src/pdf_edit.rs`), por páxina:
   - quita do fluxo de contido as letras que caen na zona (`clean_page`, o mesmo camiño que «Tapar»), mantendo o espazado do resto da liña;
   - pinta o fondo escollido (ou nada con «Transparente») e, se hai imaxe debaixo, pinta tamén sobre ela;
   - escribe o texto novo cunha das 12 letras estándar do PDF (WinAnsi) ou cunha TrueType do sistema incrustada, co aliñado (esquerda, centro, dereita) e a rotación da páxina;
   - se a páxina non se pode limpar, **cobre** a zona co fondo e o aviso di que o texto antigo segue no ficheiro; con fondo transparente non garda.
4. A copia vai a un ficheiro novo (`-editado`); o orixinal non se toca.

## Límites coñecidos

- Só se escribe con letras da páxina de códigos 1252 (latino occidental, € e comiñas tipográficas). Cirílico, grego, árabe ou CJK dan aviso e non deixan gardar.
- O texto vertical ou xirado dentro da páxina non se pode escoller coa liña; hai que arrastrar unha zona.
- Nas dixitalizacións non hai texto: a zona márcase á man e o fondo escóllese.
- Imaxes CCITT ou JBIG2 baixo a zona non se poden repintar: dá erro en vez de gardar mal.
- Só na app (non hai versión web: necesita o motor en Rust).

## Como se verifica

Cada cambio nesta función repite as tres capas:

1. **Motor** (`cargo test -p trasno-engine --test it -- pdf_edit`): palabra cambiada sen mover o resto, bytes en WinAnsi (ñ, á, ç, €, comiñas, parénteses e barra), letras non permitidas, Helvetica sen anchos, cobertura de reserva, fondo transparente, varias liñas e letras, páxinas xiradas 0/90/180/270, imaxe baixo a zona, aliñados con anchos exactos, letra do sistema e ensaio. `pdf_edit_real` repite as liñas de PDF reais (Word, Edge/Skia, pdf-lib).
2. **App real** (`node scripts/e2e/run.mjs pdf-editar`): fai clic e arrastra de verdade no visor, edita, garda e le o resultado con pdf.js (texto antigo fóra, novo dentro, resto igual, orixinal byte a byte). Cobre Word, Edge, pdf-lib en varias páxinas (A4, A5 e xirada), aliñado á dereita, fondo transparente, páxina que só se pode tapar e dixitalización medida en píxeles.
3. **Regresión de Tapar** (`pdf-ferramentas`): `clean_page` é compartido.

## Contextos de proba

PDF de Word (Calibri, Times, Arial e Courier New incrustadas), de Edge (Skia), de pdf-lib (Helvetica sen anchos, varios tamaños de páxina, páxina xirada, fondo de cor), PDF feito á man con tipografía antiga e unha dixitalización só con imaxe. Os ficheiros están en `crates/trasno-engine/tests/fixtures/pdf/` sen datos persoais.
