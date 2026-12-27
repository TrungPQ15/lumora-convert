# What each conversion keeps

Converting is never perfect. This page says what to expect, so you can decide
before you delete an original. (The app never does that for you.)

## Word, Excel and PowerPoint to PDF

|                                | With LibreOffice                 | Without it ("Simplified layout") |
| ------------------------------ | -------------------------------- | -------------------------------- |
| Text, headings, lists, tables  | kept                             | kept                             |
| Pictures                       | kept                             | kept                             |
| Fonts, colours, exact position | kept if the fonts are installed  | plain, uniform style             |
| Charts, shapes, SmartArt       | kept, may differ slightly        | left out                         |
| Headers, footers, page numbers | kept                             | left out                         |
| Comments                       | as LibreOffice exports them      | left out                         |

For Excel files, LibreOffice follows the page setup saved in the file. A column
that is too narrow for its number shows `###`, as it does when printed from
Excel. The built-in layout sizes columns to their content instead, and shows
plain values without their number format.

Install LibreOffice from [libreoffice.org](https://www.libreoffice.org) and
restart the app; it is found by itself. Set the environment variable
`LUMORA_CONVERT_SOFFICE` to the path of `soffice` when it is in an unusual place.

## PDF to DOCX, MD, HTML and TXT

A PDF stores letters at positions, not paragraphs, so the structure is worked out
from the layout.

- Text, headings, simple lists and tables are recognised.
- Nested lists become flat lists, and multi-column pages may need a check.
- A scanned PDF has no text. The app says so instead of writing an empty file;
  convert it to PNG or JPG. Text recognition (OCR) is not included.
- Files with a password have to be unlocked first.

## PDF to PNG, JPG and WEBP

Every page becomes a picture at 200 dots per inch, named `report-1.png`,
`report-2.png` and so on.

## Spreadsheets

- XLSX to CSV writes one file per sheet that has data: `orders-January.csv`.
- XLS, ODS and CSV to XLSX keep values, with numbers and dates as real numbers
  and dates. Formulas become their last result. Styling is not copied.
- Hidden sheets are left out of PDF and documents, so nothing is revealed that
  the spreadsheet did not show.
- A layout as pages stops at 200,000 cells. Choose XLSX or CSV for more.

## Pictures

- A picture placed in a PDF gets a page of its own.
- GIF and TIFF files give their first picture only.
- Transparent areas become white in JPG.
- Camera data, such as where a photo was taken, is not copied to PNG, JPG and
  WEBP results.

## Markdown

Pictures from the source are saved in a folder next to the file, such as
`report-images`.

## Merging into one PDF

Pages are copied as they are, in the order of the list. Bookmarks and fillable
form fields are not carried over. If one file fails, nothing is merged until it
is fixed or removed.

## Stopping

**Stop** ends a batch at once in most cases; a very large file finishes its
current step first. Files that are done stay, unfinished ones leave nothing
behind, and the same button then converts the rest. A stopped merge starts
from the top, because a merged PDF needs all its files.

## Names of results

Results go next to each source, or into the folder you choose. When two sources
have the same name, the type is added: `report (docx).pdf`, `report (xlsx).pdf`.
When a name is taken, a number is added: `report (1).pdf`.
