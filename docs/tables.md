# Tables that calculate

Design of tables in notebooks: several in one notebook, with formulas that also read tables on
other pages. The core has all of it (`core/notation-core/src/{table,number,formula,sheet}.rs`,
`notebook/tables.rs`); apps draw what `Notebook::tables` gives them and pass on what was typed
or written by hand. Nothing here needs a service of the system, so Linux has the same tables.
The fields in the file are in [file-format.md](file-format.md#table).

## Model

- A **table** belongs to a page, like a text box: a frame, a name, a size for its letters.
  It is drawn under text boxes and ink.
- **Rows and columns** are lines with an id, a sort key, a size, and a role: header, body or
  footer (totals). A column can have a format for its cells.
- A **cell** is named by the ids of its row and column. It holds text, a number, a date, a
  formula, or a formula that was not understood, as typed. How it looks is kept apart.

Everything that can change is a last-writer-wins register, as in the rest of the notebook.
Results are never written: each device calculates them.

### References

A formula in the file names tables, rows and columns by id. `=SOMMA(Costi!D2:D6)*1,22` is
`SUM([<table>|<column>|*])*1.22`. So

- inserting, moving and renaming change nothing in the file, only how a formula is written
  when it is shown (`D3`, a new name);
- an area is what lies between its first and last row and column. If one of these is deleted
  the area shrinks. If it is moved away, the move also rewrites the formulas that end there, so
  that the rows that stay are still added up;
- **an area that covers the whole body is stored as "all of the body"** (`*`): rows added at
  the end count, also when two devices add one each at the same time. Empty rows at the end of
  the table do not matter. This holds in formulas of any table;
- a formula written under the rows it adds up makes its row a **footer**, with those after it.
  Adding a row at the end puts it before the totals. A running total such as `D$2:D6` in
  row 6 is not taken for a total;
- a new row takes the formulas its neighbours share (`=B5*C5`).

Copies (a page, or tables through the clipboard) get new table ids. References among the
copied tables go to the copies; the others still read the table they read before, or are
errors in another notebook. Filling cells from another moves references by as much, except
those with `$`.

### What is around a table

Ink is not in the table: it is of the page, over it. A stroke that has at least half of its length
inside a table, with its name, goes with it when it is moved, cut or copied (`select_table_with_ink`),
in the same step to undo. One that only touches it stays. Rows moved or added inside a table leave
its ink where it is, and deleting a table leaves it on the page.

A table that gets longer (rows added or pasted, higher rows) pushes down those under it, with their
ink, one after the other, in the same step. Only those that start under its end and that it would
meet going down move, as much as it takes to keep the distance they had, or 30 points if they were
farther: until then they stay. One that gets shorter moves nothing, and neither does moving or pasting a whole
table over others. Turned tables neither push nor are pushed.

Nothing leaves the page: without room for all, the rows or the height are refused as a whole and
nothing changes (`table_room` tells how much there is). A table that was already longer than its page can
still grow.

What moved is written as any other move, not calculated again by each device, so two devices end up
with the same page. If both move the same ink at the same time, each has moved it in its own copy
and both copies stay, as with any ink.

### Two devices at once

| At the same time | Result |
| --- | --- |
| Different cells, or a cell and its format | both kept |
| The same cell | the last in log order, the same on every device |
| Rows added in the same place | both kept, in the same order everywhere |
| A row deleted, a cell written in it | the row stays deleted; undoing brings back both |
| The same name given to two tables | shown as `Costs` and `Costs (2)`; formulas know which |
| A row moved, and a formula that ends there changed | the last of the two formulas |
| All rows deleted, some on each | a table without rows; one can be added |

### Older versions of the app

Changes to tables are in a field of their own, `tables`, beside `changes`. Versions before
tables ignore fields they do not know, but skip a whole operation with a change they do not
know: this way they still read the rest of it (a duplicated page, erased ink) and count its
Lamport time. They show the notebook without its tables, can write in it, and lose nothing: logs
are only appended to, also when a notebook is made secure. `version` stays 1.
What they can not do is copy tables, with a page or a selection, or print them. A later
version can add changes to `tables`: those not known are skipped one by one.

### Deleting a table that is read

Formulas show `#REF!` and keep the reference in the file, so undoing brings them back. The same
goes for its page, and for a row or a column read as a single cell. Before deleting, an app can
ask how many formulas of other tables read it (`readers_of`) and say so. But if such a
formula is edited while the table is gone, the error takes the place of the reference.

### Cutting and pasting

Deleting only hides a table, so one that was cut is still known when it is pasted. The new table
has other ids, and in the same step the formulas that read the old one, if it is not shown, read
the new one: they work again, on any page of the notebook. A table that was only copied is another
one, and nothing reads it.

Cells copied (`copy_cells`) keep their formulas and formats. Pasted (`paste_cells`), their
references move along as when a cell is filled. Of cells that were cut they stay, but for those to
the cells cut with them, and what read those cells reads the new ones. All of this is written as
changes of cells that older versions of the core know.

### Limits

By hand: 1000 rows, 50 columns, 200 tables, 10 000 characters in a cell, 2000 in a formula, 100
levels in it. What a file has beyond these is still read. A page does not grow with a table.

With 5000 numbers and 3000 formulas in one table, 1000 of which add up 500 cells each on
average, a release build on a Mac takes 17 ms to open it and 9 ms after the cell everything
depends on changes; a cell nothing much depends on takes well under a millisecond.

## Formulas

`+ - * / ^`, parentheses, `%`, `= <> < <= > >=`, text in quotes, `A1`, `A1:B5`, `B:B`, `2:5`,
`Costs!B7`, `'May trip'!B7`. Names of functions are read in English and Italian by everyone, and
shown in Italian when the app is in Italian, else in English.

| | |
| --- | --- |
| `SUM` `AVERAGE` `MIN` `MAX` `COUNT` | `SOMMA` `MEDIA` `MIN` `MAX` `CONTA`: of cells, only those with a number |
| `SUMIF` `COUNTIF` | `SOMMA.SE` `CONTA.SE`: `(area; condition; area to add)`, condition `"Wood"` or `">=1,5"` |
| `IF` `ROUND` `ABS` `SQRT` | `SE` `ARROTONDA` `ASS` `RADQ` |
| `PI` `SIN` `COS` `TAN` | `PI.GRECO` `SEN` `COS` `TAN` |

- **Angles are in degrees**, unlike in spreadsheets: drawings and machines use them. `SEN(30)` is
  0.5, and so is `SEN(30°)`: the sign is optional and stays in the formula. Apps say
  "angle in degrees" where they show the function.
- As in mathematics, `-2^2` is −4 and `2^3^2` is 512.
- The decimal separator is that of the language. With a comma, arguments are separated by `;`.
  A number is never guessed: `1.5` typed in Italian is text, `0603` and `1/4` are text everywhere.
- A formula calculates only what depends on a change, also in other tables, in order. Those that
  depend on themselves show `#CYCLE!` and the others go on.
- Errors: `#ERROR!` (not understood), `#NAME?`, `#REF!`, `#VALUE!`, `#DIV/0!`, `#NUM!`, `#CYCLE!`.
  They pass on to what reads them, but for the branch of `IF` that is not taken.

### Decimal numbers and amounts

Calculations use 64-bit floating point. Each result is rounded to the 15 significant digits that are
certain, counted for sums from the largest number added. So 0.1 + 0.2 is 0.3, comparisons
agree with what is seen, and cents never go astray. Halves are rounded away from zero
starting from the decimal number: 1.005 € is shown as 1.01 €.

A format (number with so many decimals, euro, percentage, date, text) changes what is seen and
not the value. An amount typed with more than two decimals gets a format that shows them, and
a calculated percentage shows two at most. So a column of amounts with more than two decimals can add up to a cent more or
less than what is shown: as on an invoice, `ROUND(B2*C2;2)` in each row makes them agree.

A formula without a format takes that of what it is made of: a quantity times a price is in euro.
Dates are numbers of days, so they can be subtracted, sorted out by `COUNTIF` and moved by some days.
A format of text, for a cell or a column, keeps codes such as `1206` as text when they are typed.

## Handwriting and pictures

Both only produce text, which goes through the same `set_cells` as the keyboard:

- **Pencil in a cell**: the cell being edited is a system text field, where the system turns
  handwriting into text by itself (Scribble);
- **numbers from a picture**: the app reads the picture with the text recognition of the system,
  lays the words out in rows and columns, and shows them to be checked before they are written.

Where there is neither, as on Linux, cells are typed: there `desktop/src/tables.rs` draws what
`Notebook::tables` gives, under the ink, with the same colors and sizes as `TableEditor.swift`.
A device with them leaves plain numbers and text for the others.

## In secure notebooks

Tables are encrypted like the rest, and stay out of what assistants can see.

## For later phases

- Row heights follow the text only if an app sets them. Units of measure, other currencies, colors
  of cells, joined cells and charts are not there.
