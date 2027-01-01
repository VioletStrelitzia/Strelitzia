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
