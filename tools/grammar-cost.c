// Linux-only timing fixture. Use the same -Os runtime for the old and new tables.
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <tree_sitter/api.h>
#include "language.h"

const TSLanguage *GRAMMAR(void);

static uint64_t now(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) abort();
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static uint32_t random_word(uint32_t *state) {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    return *state;
}

int main(void) {
    char text[256 * 1024];
    uint32_t len = (uint32_t)fread(text, 1, sizeof(text), stdin);
    if (!len || len == sizeof(text)) return 1;
    const TSLanguage *lang = GRAMMAR();
    TSParser *parser = ts_parser_new();
    if (!ts_parser_set_language(parser, lang)) return 2;
    TSTree *tree = ts_parser_parse_string(parser, NULL, text, len);
    if (!tree) return 3;
    uint64_t check = 0;
    uint64_t start = now();
    for (unsigned i = 0; i < 5; ++i) {
        ts_tree_delete(tree);
        tree = ts_parser_parse_string(parser, NULL, text, len);
        if (!tree) return 4;
        TSNode root = ts_tree_root_node(tree);
        check += ts_node_child_count(root) + ts_node_end_byte(root);
    }
    uint64_t full = now() - start;

    // Edit one ASCII letter near each checkpoint. Points are UTF-8 byte
    // columns. Pair each edit with its inverse on the same tree.
    uint64_t edit = 0;
    for (unsigned i = 1; i <= 16; ++i) {
        uint32_t offset = len * i / 17;
        while (offset < len && (text[offset] < 'a' || text[offset] > 'z')) ++offset;
        if (offset >= len) return 5;
        TSPoint a = {0};
        for (unsigned j = 0; j < offset; ++j) {
            if (text[j] == '\n') {
                a.row++;
                a.column = 0;
            } else a.column++;
        }
        TSPoint b = {a.row, a.column + 1};
        TSInputEdit change = {offset, offset + 1, offset + 1, a, b, b};
        char saved = text[offset];
        for (unsigned pass = 0; pass < 2; ++pass) {
            text[offset] = pass == 0 ? (saved == 'x' ? 'y' : 'x') : saved;
            start = now();
            ts_tree_edit(tree, &change);
            TSTree *next = ts_parser_parse_string(parser, tree, text, len);
            if (!next) return 6;
            ts_tree_delete(tree);
            tree = next;
            edit += now() - start;
            check += ts_node_child_count(ts_tree_root_node(tree));
        }
    }
    ts_tree_delete(tree);
    ts_parser_delete(parser);

    // Real iterator over every dense state. Do not time allocation.
    TSLookaheadIterator *it = ts_lookahead_iterator_new(lang, 0);
    uint32_t states = lang->large_state_count & 0x3fffffffU;
    uint64_t emitted = 0;
    start = now();
    for (unsigned step = 0; step < 3; ++step) {
        for (uint32_t i = 0; i < states; ++i) {
            if (!ts_lookahead_iterator_reset_state(it, (TSStateId)i)) return 7;
            while (ts_lookahead_iterator_next(it)) {
                check += ts_lookahead_iterator_current_symbol(it);
                emitted++;
            }
        }
    }
    uint64_t lookahead = now() - start;
    ts_lookahead_iterator_delete(it);

    // Stress the extra indirection separately from sequential parser work.
    static uint16_t samples[65536][2];
    uint32_t seed = 103;
    for (size_t i = 0; i < 65536; ++i) {
        samples[i][0] = random_word(&seed) % states;
        samples[i][1] = random_word(&seed) % lang->symbol_count;
    }
    start = now();
    for (size_t pass = 0; pass < 8; ++pass) {
        for (size_t i = 0; i < 65536; ++i)
            check += ts_language_lookup(lang, samples[i][0], samples[i][1]);
    }
    uint64_t lookup = now() - start;
    printf("{\"full_ns\":%llu,\"edit_ns\":%llu,\"lookahead_ns\":%llu,"
           "\"lookup_ns\":%llu,\"emitted\":%llu,\"check\":%llu}\n",
           (unsigned long long)full, (unsigned long long)edit,
           (unsigned long long)lookahead, (unsigned long long)lookup,
           (unsigned long long)emitted, (unsigned long long)check);
    return 0;
}
