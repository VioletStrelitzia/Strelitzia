"""One-shot data preview. Embedded in the app, invoked only by an explicit action."""
import csv
import io
import json
import os
import sys

LIMIT = 2 << 20
COLUMNS = 128
ROWS = 1000


def cell(value):
    if value is None:
        return ""
    if isinstance(value, bytes):
        return "0x" + value[:512].hex() + ("…" if len(value) > 512 else "")
    return str(value)


class Preview:
    def __init__(self):
        self.output = io.BytesIO()
        self.line = io.StringIO()
        self.writer = csv.writer(self.line)
        self.partial = False
        self.count = 0

    def row(self, values):
        fields = []
        for v in values:
            s = cell(v)
            if len(s) > 4096:
                self.partial = True
                s = s[:4095] + "…"
            fields.append(s.replace("\0", "�"))
        self.line.seek(0)
        self.line.truncate()
        self.writer.writerow(fields)
        raw = self.line.getvalue().encode("utf-8")
        if self.output.tell() + len(raw) > LIMIT:
            self.partial = True
            return False
        self.output.write(raw)
        self.count += 1
        return True

    def send(self, names, header, total, cols):
        if len(names) > 2048 or sum(len(name) for name in names) > 32768:
            raise ValueError
        info = dict(names=names, header=header, rows=total, columns=cols,
                    partial=self.partial or cols > COLUMNS or total > self.count - int(header))
        output = sys.stdout.buffer
        output.write(json.dumps(info, ensure_ascii=False).encode("utf-8") + b"\n")
        output.write(self.output.getbuffer())


def xls(source, index):
    import xlrd

    if os.fstat(source.fileno()).st_size > 32 << 20:
        raise ValueError
    book = xlrd.open_workbook(file_contents=source.read(), on_demand=True, ragged_rows=True)
    sheet = book.sheet_by_index(index)
    preview = Preview()
    for r in range(min(sheet.nrows, ROWS)):
        row = []
        for col in range(min(sheet.row_len(r), COLUMNS)):
            item = sheet.cell(r, col)
            value = item.value
            if item.ctype == xlrd.XL_CELL_BOOLEAN:
                value = bool(value)
            elif item.ctype == xlrd.XL_CELL_DATE:
                value = xlrd.xldate_as_datetime(value, book.datemode).isoformat(" ")
            elif item.ctype == xlrd.XL_CELL_NUMBER and value.is_integer():
                value = int(value)
            row.append(value)
        if not preview.row(row or [""]):
            break
    preview.send(book.sheet_names(), False, sheet.nrows, sheet.ncols)


def columnar(source, kind):
    import pyarrow as pa

    pa.set_cpu_count(1)
    pa.set_io_thread_count(1)
    if kind == "Parquet":
        import pyarrow.parquet as pq

        reader = pq.ParquetFile(source, pre_buffer=False, arrow_extensions_enabled=False,
                                thrift_string_size_limit=8 << 20, thrift_container_size_limit=1000000)
        names = reader.schema_arrow.names
        total = reader.metadata.num_rows
        batches = reader.iter_batches(batch_size=64, columns=names[:COLUMNS], use_threads=False)
    else:
        if os.fstat(source.fileno()).st_size > 32 << 20:
            raise ValueError
        reader = pa.ipc.open_file(source)
        names = reader.schema.names
        total = None
        batches = (reader.get_batch(i) for i in range(reader.num_record_batches))
    if not names or len(names) > 16384 or len(set(names)) != len(names):
        raise ValueError
    preview = Preview()
    preview.row(names[:COLUMNS])
    for batch in batches:
        if batch.nbytes > 32 << 20:
            raise ValueError
        for row in range(batch.num_rows):
            if preview.count > ROWS or not preview.row(batch.column(i)[row].as_py()
                                                       for i in range(min(len(names), COLUMNS))):
                if total is None:
                    preview.partial = True
                preview.send(["Data"], True, total or preview.count - 1, len(names))
                return
    preview.send(["Data"], True, total or preview.count - 1, len(names))


def main():
    kind, path, index = sys.argv[1:]
    if sys.platform.startswith("linux"):
        import resource
        _, hard = resource.getrlimit(resource.RLIMIT_AS)
        cap = 1536 << 20
        resource.setrlimit(resource.RLIMIT_AS, (cap if hard < 0 else min(cap, hard), hard))
    with open(path, "rb") as source:
        if kind == "XLS":
            xls(source, int(index))
        elif kind in ("Parquet", "Arrow"):
            columnar(source, kind)
        else:
            raise ValueError


if __name__ == "__main__":
    try:
        main()
    except ImportError:
        print("missing")
    except Exception:
        print("invalid")
