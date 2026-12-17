// Stand-in for `msvcrt.lib`, see `build.rs`.
//
// `cstd/io.rs` of CommonLib-SkyrimLib calls these through import pointers, as
// functions of a DLL. Here the pointers lead to the static C runtime.

#include <stdio.h>
#include <wchar.h>

#define IMPORT(name) const void* const __imp_##name = (const void*)name

#pragma warning(disable : 4152 4996)
IMPORT(fopen);
IMPORT(_wfopen);
IMPORT(fclose);
IMPORT(fread);
IMPORT(fwrite);
IMPORT(fgets);
IMPORT(fseek);
IMPORT(ftell);
IMPORT(ferror);
IMPORT(fflush);
