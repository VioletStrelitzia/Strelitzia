# Data in the native parser

Reproduce from the repository root with CPython 3.14 and Unicode 16.0.0.

```sh
python3.14 -B tools/markdown_tables.py
```

By default the script generates both tables in memory and checks every byte. Pass
`--write` to replace the generated files when reviewing a data update.

- `names.bin` contains the 2,125 semicolon-terminated entries of
  [html.entities.html5](https://docs.python.org/3.14/library/html.entities.html),
  sorted by ASCII name. The prefix is a little-endian `u16` offset table with an
  end sentinel. Each entry joins the name (without `;`), NUL and UTF-8 value.
  The [HTML character reference listing](https://html.spec.whatwg.org/multipage/named-characters.html)
  defines the names. The CPython data was filtered, sorted and repacked for lookup.
  Copyright (c) 2001 Python Software Foundation; All Rights Reserved.
  [Python notices](PYTHON-LICENSE.txt).
- `punct.bin` stores little-endian `u32` transitions into and out of non-ASCII
  punctuation and symbol classes. Source data comes from
  [unicodedata.category](https://docs.python.org/3.14/library/unicodedata.html).
  Copyright © 1991–2024 Unicode, Inc.
  [Unicode License v3](UNICODE-LICENSE.txt) · [upstream](https://www.unicode.org/license.txt).

Both files are data only. The native parser uses no generated Markdown grammar,
HTML renderer, test output or external runtime.

## Label folding and grapheme boundaries

These tables use the Unicode 18.0.0 inputs of the preceding label and cursor
implementations. The punctuation classifier above keeps its own reviewed
version. Copyright © 1991–2027 Unicode, Inc. Distributed under the
[Unicode License v3](UNICODE-LICENSE.txt).

- `fold.bin` packs default full mappings C and F from
  [CaseFolding.txt](https://www.unicode.org/Public/18.0.0/ucd/CaseFolding.txt).
  Single-scalar rows store a start, length, stride and mapped base. Expansions
  point into a contiguous UTF-8 pool. The [test fixture](../tests/data/fold.txt)
  stores all changed scalars expanded in hexadecimal.
- [`grapheme.bin`](../../violet-core/tables/grapheme.bin) combines
  [GraphemeBreakProperty](https://www.unicode.org/Public/18.0.0/ucd/auxiliary/GraphemeBreakProperty.txt),
  [Extended_Pictographic](https://www.unicode.org/Public/18.0.0/ucd/emoji/emoji-data.txt)
  and [Indic_Conjunct_Break](https://www.unicode.org/Public/18.0.0/ucd/DerivedCoreProperties.txt).
  Hangul LV/LVT syllables use arithmetic. A two-byte offset per page of
  256 scalars points to pairs of low byte and new properties.
  [Unicode test cases](../../violet-core/tests/data/grapheme.txt) retain the
  break flags and input scalars from [GraphemeBreakTest](https://www.unicode.org/Public/18.0.0/ucd/auxiliary/GraphemeBreakTest.txt).

[The generator](../../../tools/text_tables.py) checks the five input digests
before use. Only the explicit fetch command needs a connection. Test data
is excluded from the application. To review an update, inspect the changes
to the rule set, digests and test oracle before using `--write`.

~~~sh
python3 -B tools/text_tables.py --fetch
python3 -B tools/text_tables.py
~~~
