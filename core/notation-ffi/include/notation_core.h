// C interface of the Notation core (Rust crate notation-ffi).
// Keep in sync with core/notation-ffi/src/lib.rs.
//
// All functions on one notebook must be called from one thread at a time.
// Strings in: NUL-terminated UTF-8. Strings out: free with nt_string_free.
// Meshes out: free with nt_mesh_free. On failure functions return NULL,
// false or -1 and nt_last_error() describes the error.

#ifndef NOTATION_CORE_H
#define NOTATION_CORE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct NtNotebook NtNotebook;

// Page templates.
enum {
    NT_TEMPLATE_BLANK = 0,
    NT_TEMPLATE_LINED = 1,
    NT_TEMPLATE_GRID = 2,
    NT_TEMPLATE_DOTTED = 3,
    NT_TEMPLATE_GENKOYOSHI = 4,  // Japanese manuscript paper
    NT_TEMPLATE_VERTICAL = 5,    // lines for vertical writing
};
// Tools.
enum {
    NT_TOOL_PEN = 0,          // felt-tip pen
    NT_TOOL_HIGHLIGHTER = 1,
    NT_TOOL_BALLPOINT = 2,
    NT_TOOL_FOUNTAIN = 3,
    NT_TOOL_BRUSH = 4,
    NT_TOOL_PENCIL = 5,
};
// Vertex materials.
enum { NT_MATERIAL_SOLID = 0, NT_MATERIAL_GRAPHITE = 1 };

// One input sample in page coordinates (points). Pressure is normalized
// force 0...1, altitude and azimuth in radians, timestamp in seconds.
typedef struct {
    float x;
    float y;
    float pressure;
    float altitude;
    float azimuth;
    double timestamp;
} NtSample;

typedef struct {
    uint32_t tool;   // NT_TOOL_*
    uint32_t color;  // 0xRRGGBBAA
    float width;     // nominal width in points
    uint32_t dash;   // 0 solid, 1 dashed, 2 dotted
    uint32_t flags;  // bit 0: width follows pressure (highlighter)
} NtStyle;

// 28 bytes: position in page points, depth (draw with depth test "less"),
// color as RGBA8 (bytes r, g, b, a in memory order), material (NT_MATERIAL_*),
// edge: 0 on a stroke's centre line, +-1 at its edges (interpolate, use |edge|).
// texture_scale: size of texture detail relative to default (pencil grain).
// For NT_MATERIAL_GRAPHITE the color alpha is graphite coverage (0...1).
typedef struct {
    float x;
    float y;
    float z;
    uint32_t color;
    uint32_t material;
    float edge;
    float texture_scale;
} NtVertex;

typedef struct {
    const NtVertex *vertices;
    size_t vertex_count;
    const uint32_t *indices;  // triangle list
    size_t index_count;
} NtMesh;

// A line of handwriting: the key changes with its strokes, height is that of a
// typical letter in points.
typedef struct {
    uint64_t key;
    float height;
    uint32_t stroke_count;
} NtInkLine;

// Lines from the top of the page; the strokes of all lines one after the other:
// how many points each has, and their x, y in points of the page as shown.
typedef struct {
    const NtInkLine *lines;
    size_t line_count;
    const uint32_t *point_counts;
    const float *xy;
} NtInkLines;

const char *nt_last_error(void);
void nt_string_free(char *s);
void nt_mesh_free(NtMesh *mesh);
float nt_page_width(void);
float nt_page_height(void);
const char *nt_package_extension(void);

// Lifecycle. `device` is a stable id of this installation ([A-Za-z0-9_-], <= 64 chars).
NtNotebook *nt_notebook_create(const char *path, const char *device, const char *id, const char *title, uint32_t tmpl);
NtNotebook *nt_notebook_open(const char *path, const char *device);
// For the list: also a secure notebook that is locked. Of that only title, folder, cover,
// favorite and deletion are known, and can be changed.
NtNotebook *nt_notebook_open_listed(const char *path, const char *device);
bool nt_notebook_is_locked(const NtNotebook *nb);
// What the list shows of a secure notebook while locked is not up to date; corrects it (then flush).
bool nt_notebook_is_listing_old(const NtNotebook *nb);
bool nt_notebook_update_listing(NtNotebook *nb);
void nt_notebook_free(NtNotebook *nb);
char *nt_notebook_summary_json(const char *path);

// Secure notebooks (docs/file-format.md): encrypted, they open only while their
// vault is unlocked, with the functions of the others. Safe from any thread.
// Passwords in Unicode normalization form C. NULL or false: see nt_last_error.
char *nt_vault_create(const char *password);                        // its id; unlocked
char *nt_vault_unlock(const char *package, const char *password);   // its id
char *nt_vault_secret(const char *vault);                           // for the system's keychain only
char *nt_vault_restore(const char *secret);                         // its id
// The lock of a vault, to keep while it has no notebooks: useless without the password.
// Notebooks can be made secure with it while the vault is locked.
char *nt_vault_lock_json(const char *vault);
bool nt_vault_can_protect(const char *lock);
char *nt_vault_unlock_json(const char *lock, const char *password); // its id
char *nt_vaults_unlocked_json(void);                                // ["…"]
void nt_vaults_lock(void);                                          // open notebooks keep their key
int32_t nt_vault_is_password(const char *vault, const char *password);  // 1 yes, 0 no, -1 error
bool nt_vault_change_password(const char *vault, const char *password); // then update the lock of each notebook
char *nt_package_json(const char *package);                         // {"id":…,"vault":… or null,"revision":…}, also while locked
bool nt_package_is_lock_old(const char *package);
bool nt_package_update_lock(const char *package);
// Copy with another id, secure or (vault NULL) not secure. The original is not changed.
bool nt_package_convert(const char *from, const char *into, const char *id, const char *vault);
bool nt_package_protect_locked(const char *from, const char *into, const char *id, const char *lock);
NtNotebook *nt_notebook_create_secure(const char *vault, const char *path, const char *device, const char *id, const char *title, uint32_t tmpl);

// Documents in a package ("assets/…"), in clear; encrypted on disk if it is secure.
typedef struct {
    const uint8_t *data;
    size_t count;
} NtBytes;
NtBytes *nt_asset_read(const char *package, const char *path);
void nt_bytes_free(NtBytes *bytes);
bool nt_asset_add(const char *package, const char *path, const char *source);
int32_t nt_notebook_reload(NtNotebook *nb);   // 1 changed, 0 unchanged, -1 error
bool nt_notebook_secure_recovery(NtNotebook *nb, const char *root, bool saving);
int32_t nt_notebook_flush(NtNotebook *nb);    // 0 ok, -1 error
bool nt_notebook_has_pending(const NtNotebook *nb);
uint64_t nt_notebook_revision(const NtNotebook *nb);
char *nt_notebook_info_json(const NtNotebook *nb);

// Edits.
void nt_notebook_set_title(NtNotebook *nb, const char *title);
void nt_notebook_set_folder(NtNotebook *nb, const char *folder);  // "" = none
void nt_notebook_set_deleted(NtNotebook *nb, uint64_t deleted);   // ms since 1970, 0 = not deleted
void nt_notebook_set_favorite(NtNotebook *nb, bool favorite);
bool nt_notebook_set_cover(NtNotebook *nb, const char *cover);    // JSON, see nt_cover_render
char *nt_notebook_add_page(NtNotebook *nb, uint32_t tmpl);
// Inserts a page after `after` (NULL: first); tmpl < 0 copies the previous page's template.
char *nt_notebook_add_page_after(NtNotebook *nb, const char *after, int32_t tmpl);
bool nt_notebook_move_page(NtNotebook *nb, const char *page, size_t index);
char *nt_notebook_duplicate_page(NtNotebook *nb, const char *page);
// Paper of a page (NULL page: all pages); color 0xRRGGBBAA; spacing 0 = template default.
bool nt_notebook_set_paper(NtNotebook *nb, const char *page, float width, float height, uint32_t color, float spacing);
// Turns a page with its ink by clockwise quarter turns (negative: counter-
// clockwise); whole_document: all pages of the imported document it comes from.
// Page sizes and coordinates are always those of the page as shown.
bool nt_notebook_rotate_page(NtNotebook *nb, const char *page, int32_t quarter_turns, bool whole_document);
// One page per document page (sizes: count w,h pairs), background asset path
// relative to the package. Returns the first new page id.
char *nt_notebook_insert_document_pages(NtNotebook *nb, const char *after, const char *asset, const float *sizes, size_t count);
NtMesh *nt_paper_mesh(uint32_t tmpl, float width, float height, uint32_t color, float spacing);
bool nt_notebook_set_page_template(NtNotebook *nb, const char *page, uint32_t tmpl);
bool nt_notebook_delete_page(NtNotebook *nb, const char *page);
bool nt_notebook_undo(NtNotebook *nb);
bool nt_notebook_redo(NtNotebook *nb);
bool nt_notebook_can_undo(const NtNotebook *nb);
bool nt_notebook_can_redo(const NtNotebook *nb);
void nt_notebook_begin_group(NtNotebook *nb);
void nt_notebook_end_group(NtNotebook *nb);
bool nt_notebook_erase(NtNotebook *nb, const char *page, float ax, float ay, float bx, float by, float radius, bool partial);

// Library: the folders, kept beside the notebooks in directory `root`. JSON
// list of {"path":"School/Physics","listed":true,"color":"#1f7a4d","symbol":"science"};
// changes are a list of {"type":"setFolderListed","folder":…,"listed":…} and
// {"type":"setFolderStyle","folder":…,"color":…,"symbol":…}. False / NULL: error.
char *nt_library_folders_json(const char *root);
bool nt_library_change(const char *root, const char *device, const char *changes);

// Adds everything in the notebook package `from` to `into`, made if needed; the same
// notebook there is joined with it. `from` is not touched, and can be removed if the
// result is true: all of it was found in `into`. False: error.
bool nt_package_merge(const char *from, const char *into);

// Text recognized in a notebook, for devices that can not do it (recognized.rs). `found`:
// [{"type":"line","key":…,"languages":[…],"readings":[{"text","words","lines"}]}] for a line of
// nt_notebook_ink_lines, {"type":"scan","asset","page","turns","reading":{…}} for a scanned
// page. Returns how much of it was new, -1: error; with `only_look` it is not written. The
// log is recognized/<device>.jsonl in the package. Secure notebooks get nothing.
int32_t nt_recognized_add(const char *package, const char *device, const char *found, bool only_look);

// Two folders kept the same (bridge.rs); `state` is a file where it is remembered what was
// joined. The plan is {"join":[{"name","seen","copy"}],"gone":[name],"replaced":[name],
// "replacedMain":[name]}; NULL: error. `gone` and `replaced` are to be taken out of `copy`,
// `replacedMain` out of `main`.
// For each to join: nt_bridge_bring, then, if it is 1, nt_package_merge from `copy` to
// `main`, then nt_bridge_joined with that item of the plan. -1: error.
char *nt_bridge_plan_json(const char *main, const char *copy, const char *state);
int32_t nt_bridge_bring(const char *main, const char *copy, const char *name);
bool nt_bridge_joined(const char *main, const char *copy, const char *state, const char *changed);
// Folders listed in `library`: 1 if there were some to add. -1: error.
int32_t nt_bridge_library(const char *from, const char *into, bool only_look);

// Covers. A cover is JSON: {"design":"seigaiha","color":"#1f3f68","label":"slip"};
// designs, colors and default labels are in the catalog. Labels: slip, plate,
// label, band, plain, none; the first three also with rounded corners, as in
// "slip-round". Design "photo" has "asset", a picture in the package.
// An empty design means the first page.

// Where to write the title, as fractions of the cover (zero size: nowhere).
typedef struct {
    float x;
    float y;
    float width;
    float height;
    bool vertical;   // lines run down, from right to left
    bool centered;
    uint32_t color;  // 0xRRGGBBAA
} NtTitleArea;

typedef struct {
    size_t width;
    size_t height;
    const uint8_t *pixels;  // opaque RGBA, rows from the top, no padding
    NtTitleArea title;
} NtCoverImage;

// Room for the title, as fractions of the cover: before its label gets larger,
// and at most.
typedef struct {
    float usual_width;
    float usual_height;
    float max_width;
    float max_height;
    bool vertical;
} NtTitleRoom;

// Size of a laid out title, as fractions of the cover; zero: not known.
typedef struct {
    float width;
    float height;
} NtTitleSize;

char *nt_cover_catalog_json(void);
// The shell lays out the title in its room, then the label is drawn around it.
// False: no title, or a design this version does not know.
bool nt_cover_title_room(const char *cover, NtTitleRoom *out);
// These two can be called from any thread, like the one above. `notebook`: id that varies the paper
// (NULL: sample). NULL is returned for a design this version does not know.
NtCoverImage *nt_cover_render(const char *cover, const char *notebook, size_t width, NtTitleSize title);
NtCoverImage *nt_cover_render_photo(const char *cover, const uint8_t *pixels, size_t width, size_t height,
                                    NtTitleSize title);
void nt_cover_image_free(NtCoverImage *image);

// Live stroke.
bool nt_stroke_begin(NtNotebook *nb, const char *page, NtStyle style);
void nt_stroke_add(NtNotebook *nb, const NtSample *samples, size_t count);
void nt_stroke_predict(NtNotebook *nb, const NtSample *samples, size_t count);
bool nt_stroke_end(NtNotebook *nb);
// As nt_stroke_end, returning the committed path length in page points, or -1 on failure.
double nt_stroke_end_measured(NtNotebook *nb);
void nt_stroke_cancel(NtNotebook *nb);
// Replaces the live stroke with the clean shape it resembles (line, ellipse,
// polygon); later samples are ignored until nt_stroke_end. False if no shape.
bool nt_stroke_snap(NtNotebook *nb);
NtMesh *nt_stroke_active_mesh(const NtNotebook *nb);

// Meshes.
NtMesh *nt_notebook_page_mesh(NtNotebook *nb, const char *page);
// Handwriting (no highlighter) for text recognition. Free with nt_ink_lines_free.
NtInkLines *nt_notebook_ink_lines(const NtNotebook *nb, const char *page);
void nt_ink_lines_free(NtInkLines *lines);
NtMesh *nt_template_mesh(uint32_t tmpl, float width, float height);
NtMesh *nt_ring_mesh(float cx, float cy, float radius, float width, uint32_t color);

// Selection (lasso). Frame geometry in screen points:
#define NT_SELECTION_PADDING 8.0f
#define NT_HANDLE_RADIUS 7.0f
#define NT_ROTATE_HANDLE_OFFSET 28.0f
size_t nt_select_lasso(NtNotebook *nb, const char *page, const float *xy, size_t count, bool extend);
bool nt_select_at(NtNotebook *nb, const char *page, float x, float y, float radius, bool extend);
// A table, also one covered by something else, and what is drawn on it (more than half of a stroke, name
// included). False if there is none.
bool nt_select_table(NtNotebook *nb, const char *table, bool itself, bool ink);
void nt_selection_clear(NtNotebook *nb);
size_t nt_selection_count(const NtNotebook *nb);
char *nt_selection_page(const NtNotebook *nb);
bool nt_selection_bounds(const NtNotebook *nb, float *out4);
// Live transform (CGAffineTransform layout), shown until committed.
void nt_selection_set_transform(NtNotebook *nb, float a, float b, float c, float d, float tx, float ty);
NtMesh *nt_selection_mesh(NtNotebook *nb);
NtMesh *nt_selection_outline_mesh(const NtNotebook *nb, float zoom);
bool nt_selection_commit(NtNotebook *nb);
bool nt_selection_delete(NtNotebook *nb);
bool nt_selection_recolor(NtNotebook *nb, uint32_t color);
char *nt_selection_copy(NtNotebook *nb);
size_t nt_selection_paste(NtNotebook *nb, const char *page, const char *json, float x, float y);

// Text boxes. JSON as in the notebook's pages (docs/file-format.md):
// {"id":…,"page":…,"x":5012,"y":10233,"width":20000,"height":1910,"angle":0,
// "text":"…","font":"serif","size":1600,"color":"#1c1c1eff","align":"center",
// "bold":true,…}, as shown on the page; laid out and drawn by the app.
// Adding returns the new id (NULL: failed), updating false if nothing changed.
char *nt_text_add(NtNotebook *nb, const char *text);
bool nt_text_update(NtNotebook *nb, const char *text);
bool nt_text_delete(NtNotebook *nb, const char *id);
// JSON list of the ids of the selected ones: draw them with the live transform.
char *nt_selection_texts(const NtNotebook *nb);

// Tables (docs/tables.md). `locale` is {"language":"it","decimal":",","group":".","date":"d/m/y"}
// (NULL: English): how numbers, dates and formulas are written; files are the same in all.
// Rows and columns are named by id, a cell in JSON is ["row","column"]. Sizes are in 1/100 point.
// As drawn, in order, under the text boxes: [{"id","page","name","x","y","width","height","angle",
// "scale":1000,"size":1200,"rows":[{"id","size","role":"header|body|footer"}],"columns":[…],
// "cells":[{"row":0,"column":1,"text":"…","error":"division","formula":true,"align":"right",
// "bold":true}]}]. x, y and angle as for text boxes; line and letter sizes are to be multiplied
// by scale / 1000. A cell can change without its table: look at "tablesRevision" of the page in
// the info, which stays the same while only the rest of the page changes.
char *nt_tables_json(const NtNotebook *nb, const char *page, const char *locale);
// The first row is a header. Returns the id, or NULL: too many rows, columns or tables.
char *nt_table_add(NtNotebook *nb, const char *page, float x, float y, float width, size_t rows, size_t columns, const char *name);
// Returns the name it got, with a number if there is another one with the same.
char *nt_table_rename(NtNotebook *nb, const char *table, const char *name);
// Size of the letters.
bool nt_table_set_size(NtNotebook *nb, const char *table, int32_t size);
// How many formulas of other tables read some (a JSON list of ids): to say so before deleting them.
size_t nt_table_readers(const NtNotebook *nb, const char *tables);
bool nt_table_delete(NtNotebook *nb, const char *table);
// Adds rows or columns before or after `beside`, or (NULL) after the last one that is not a
// total. Returns their ids as a JSON list, empty if it could not. Rows, and larger ones, push down the
// tables under them; without room for all on the page they are refused.
char *nt_table_insert(NtNotebook *nb, const char *table, bool columns, const char *beside, bool after, size_t count);
bool nt_table_remove(NtNotebook *nb, const char *table, bool columns, const char *lines_json);
bool nt_table_move(NtNotebook *nb, const char *table, bool columns, const char *line, size_t to);
bool nt_table_set_line_size(NtNotebook *nb, const char *table, bool columns, const char *line, int32_t size);
// The same for more lines in one step: [[id, size], …].
bool nt_table_set_line_sizes(NtNotebook *nb, const char *table, bool columns, const char *sizes_json);
// How much higher it can get, in page points, with nothing leaving the page.
float nt_table_room(const NtNotebook *nb, const char *table);
bool nt_table_set_sections(NtNotebook *nb, const char *table, bool columns, size_t headers, size_t footers);
// Writes [["row","column","text"],…] as typed or written by hand: numbers, dates, text, formulas
// after "=". One undo step. False if nothing changed.
bool nt_table_write(NtNotebook *nb, const char *table, const char *cells_json, const char *locale);
// What is written in a cell, to edit it.
char *nt_table_input(const NtNotebook *nb, const char *table, const char *row, const char *column, const char *locale);
// How a cell would look with a text in it, to show it while it is written; with what is there
// already, why it has an error. {"kind":"empty|text|number|date|formula","result":"33,06 €",
// "error":"division","cause":{"why":"empty|zero|text|error","table","row","column","name":"B3"},
// "refs":[{"start":1,"length":5,"table","rows":[1,3],"columns":[3,3]}],"style":{…},"shown":"currency"}.
// Places of references are in UTF-16 units; their rows and columns are the first and the last one.
char *nt_table_look(const NtNotebook *nb, const char *table, const char *row, const char *column, const char *text, const char *locale);
// [["SUM","SOMMA"],…]: the functions, in English and in the language.
char *nt_table_functions(const char *locale);
// How a cell, or an area by two corners ([["r","c"],["r","c"]]), is written in a formula of the
// table `from`.
char *nt_table_reference(const NtNotebook *nb, const char *from, const char *table, const char *corners_json);
// Copies a cell to others of its table; references move along, but for those with $.
bool nt_table_fill(NtNotebook *nb, const char *table, const char *from_json, const char *to_json);
// Cells for the clipboard, where rows and columns (JSON lists of ids) cross; and back in a table of the
// same notebook, from a cell on. `is_cut`: references stay, and what read those cells reads the new ones.
char *nt_table_copy(const NtNotebook *nb, const char *table, const char *rows_json, const char *columns_json);
bool nt_table_paste(NtNotebook *nb, const char *table, const char *at_json, const char *cells_json, bool is_cut);
// {"format":"auto|number|currency|percent|date|text","decimals":2,"align":"center","bold":true};
// NULL: as the column.
bool nt_table_set_style(NtNotebook *nb, const char *table, const char *cells_json, const char *style_json);
bool nt_table_set_column_style(NtNotebook *nb, const char *table, const char *column, const char *style_json);
// JSON list of the ids of the selected ones: draw them with the live transform.
char *nt_selection_tables(const NtNotebook *nb);

// A stroke that belongs to no notebook, as it would be drawn on a page.
NtMesh *nt_stroke_mesh(const NtSample *samples, size_t count, NtStyle style);
NtMesh *nt_polyline_mesh(const float *xy, size_t count, float width, float dash, float gap, uint32_t color);

#ifdef __cplusplus
}
#endif

#endif
