/* A singly linked list of integers: push, remove, free. */

#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct node {
    int value;
    struct node *next;
} node;

typedef struct {
    node *head;
    size_t len;
} list;

static void list_init(list *l)
{
    l->head = NULL;
    l->len = 0;
}

static int list_push(list *l, int value)
{
    node *n = malloc(sizeof *n);
    if (n == NULL) {
        return -1;
    }
    n->value = value;
    n->next = l->head;
    l->head = n;
    l->len += 1;
    return 0;
}

/* Remove the first node holding `value`. The trick worth knowing:
   walk a pointer-to-the-link-that-points-at-this-node, and there is
   no head case to special-case. */
static int list_remove(list *l, int value)
{
    node **link = &l->head;
    while (*link != NULL) {
        node *n = *link;
        if (n->value == value) {
            *link = n->next;
            free(n);
            l->len -= 1;
            return 1;
        }
        link = &n->next;
    }
    return 0;
}

static void list_free(list *l)
{
    node *n = l->head;
    while (n != NULL) {
        node *next = n->next;
        free(n);
        n = next;
    }
    l->head = NULL;
    l->len = 0;
}

int main(void)
{
    list l;
    list_init(&l);

    for (int i = 1; i <= 5; i++) {
        assert(list_push(&l, i * 10) == 0);
    }
    assert(l.len == 5);

    assert(list_remove(&l, 30) == 1);
    assert(list_remove(&l, 42) == 0);
    assert(l.len == 4);

    printf("remaining:");
    for (node *n = l.head; n != NULL; n = n->next) {
        printf(" %d", n->value);
    }
    printf("\n");

    list_free(&l);
    return 0;
}
