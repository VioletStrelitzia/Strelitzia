// Standalone probe for both the locked and packed Tree-sitter C runtimes.
// Input strings are short UTF-8 fixtures supplied by test-parsers.py.
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <tree_sitter/api.h>

extern const TSLanguage *GRAMMAR(void);

static TSPoint point(const char *data, size_t offset) {
    TSPoint result = {0, 0};
    for (size_t i = 0; i < offset; ++i) {
        if (data[i] == '\n') {
            result.row++;
            result.column = 0;
        } else {
            result.column++;
        }
    }
    return result;
}

static void dump(TSNode node) {
    printf("%u:%u-%u:%d%d%d ", ts_node_symbol(node), ts_node_start_byte(node),
           ts_node_end_byte(node), ts_node_is_named(node), ts_node_is_error(node),
           ts_node_is_missing(node));
    for (uint32_t i = 0; i < ts_node_child_count(node); ++i)
        dump(ts_node_child(node, i));
}

static void edit(TSTree *tree, const char *before, const char *after) {
    size_t a = 0, b = strlen(before), c = strlen(after);
    while (a < b && a < c && before[a] == after[a]) ++a;
    while (a && (before[a] & 0xc0) == 0x80) --a;
    while (b > a && c > a && before[b-1] == after[c-1]) { --b; --c; }
    while ((before[b] & 0xc0) == 0x80) { ++b; ++c; }
    TSInputEdit change = {
        .start_byte = (uint32_t)a, .old_end_byte = (uint32_t)b, .new_end_byte = (uint32_t)c,
        .start_point = point(before, a), .old_end_point = point(before, b),
        .new_end_point = point(after, c),
    };
    ts_tree_edit(tree, &change);
}

int main(int argc, const char **argv) {
    const TSLanguage *language = GRAMMAR();
    TSParser *parser = ts_parser_new(), *reference = ts_parser_new();
    assert(ts_parser_set_language(parser, language));
    assert(ts_parser_set_language(reference, language));
    TSTree *previous = NULL;
    for (int i = 1; i < argc; ++i) {
        if (previous) edit(previous, argv[i-1], argv[i]);
        size_t len = strlen(argv[i]);
        TSTree *tree = ts_parser_parse_string(parser, previous, argv[i], (uint32_t)len);
        TSTree *full = ts_parser_parse_string(reference, NULL, argv[i], (uint32_t)len);
        assert(tree && full);
        TSNode root = ts_tree_root_node(tree);
        char *a = ts_node_string(root), *b = ts_node_string(ts_tree_root_node(full));
        if (strcmp(a,b) != 0 || ts_node_has_error(root) != (i == 2)) {
            fprintf(stderr, "Unexpected result at step %d\n%s\n%s\n", i, a, b);
            return 2;
        }
        puts(a);
        dump(root);
        putchar('\n');
        free(a);
        free(b);
        ts_tree_delete(full);
        if (previous) ts_tree_delete(previous);
        previous = tree;
    }
    ts_tree_delete(previous);
    ts_parser_delete(parser);
    ts_parser_delete(reference);

    uint32_t states = ts_language_state_count(language);
    uint64_t transitions = 0;
    for (uint32_t i=0; i<states; i++) {
        TSLookaheadIterator *it = ts_lookahead_iterator_new(language,(TSStateId)i);
        assert(it);
        while (ts_lookahead_iterator_next(it)) {
            TSSymbol symbol = ts_lookahead_iterator_current_symbol(it);
            TSStateId next = ts_language_next_state(language,(TSStateId)i,symbol);
            printf("%u %u %u\n", i, symbol, next);
            transitions++;
        }
        ts_lookahead_iterator_delete(it);
    }
    printf("%u %llu\n", states, (unsigned long long)transitions);
    return 0;
}
