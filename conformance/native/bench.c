// Native layout speed of one NitroUI layout provider: the tree of conformance/bench.ts (a list of cards: an avatar, a
// column with a title and a subtitle, a badge on every third card), built and laid out through the provider's C
// contract with a C text measure, so the numbers are the provider's alone (no JS, no FFI).
//
//   build/bench-native <provider.dylib> props|css <cards> <runs> [stylesheet.bin]
//
// `css` (nucss only) gives the nodes elements and classes and loads the compiled stylesheet of bench.ts.
// Prints one JSON object: medians in ms, and the number of text measure calls.
#include <NitroLayout/Layout.h>
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static NLNodeRef (*Create)(float);
static void (*Destroy)(NLNodeRef);
static void (*Append)(NLNodeRef, NLNodeRef);
static void (*Solve)(NLNodeRef, float, float);
static void (*Apply)(NLNodeRef);
static void (*SetWidth)(NLNodeRef, float, NLLengthUnit);
static void (*SetHeight)(NLNodeRef, float, NLLengthUnit);
static void (*SetFlexGrow)(NLNodeRef, float);
static void (*SetFlexShrink)(NLNodeRef, float);
static void (*SetFlexDirection)(NLNodeRef, NLFlexDirection);
static void (*SetRowGap)(NLNodeRef, float, NLLengthUnit);
static void (*SetColumnGap)(NLNodeRef, float, NLLengthUnit);
static void (*SetAlignItems)(NLNodeRef, NLAlignment);
static void (*SetPadding)(NLNodeRef, NLEdge, float, NLLengthUnit);
static void (*SetMeasure)(NLNodeRef, void*, NLMeasureCallback);
static int32_t (*SetStylesheet)(const uint8_t*, size_t);
static void (*SetEnvironment)(float, float, bool, float, float, float, float, float);
static void (*SetElement)(NLNodeRef, uint16_t);
static void (*SetClassName)(NLNodeRef, const char*, size_t);

static int css;
static long measures;
static const float WIDTH = 430, HEIGHT = 932;

static NLSize measure(void* context, float w, NLConstraintMode wm, float h, NLConstraintMode hm) {
  measures++;
  float words = (float)(uintptr_t)context;
  float natural = words * 30;
  float width = wm == NLMeasureExactly ? w : wm == NLMeasureAtMost ? (natural < w ? natural : w) : natural;
  float perLine = (float)(int)((width + 0.001f) / 30);
  if (perLine < 1) perLine = 1;
  float lines = words / perLine;
  float height = (float)(int)lines == lines ? lines * 20 : ((int)lines + 1) * 20;
  if (hm == NLMeasureExactly) height = h;
  else if (hm == NLMeasureAtMost && height > h) height = h;
  return (NLSize){width, height};
}

static void cls(NLNodeRef n, const char* c) { SetClassName(n, c, strlen(c)); }

static NLNodeRef node(uint16_t element, const char* c) {
  NLNodeRef n = Create(1);
  if (css) {
    SetElement(n, element);
    cls(n, c);
  }
  return n;
}

static NLNodeRef text(const char* c, uintptr_t words) {
  NLNodeRef n = node(2, c);
  SetMeasure(n, (void*)words, measure);
  return n;
}

typedef struct {
  NLNodeRef root, list, firstAvatar, firstCard;
  NLNodeRef* all;
  int count;
} Tree;

static void pad(NLNodeRef n, float v) {
  for (int e = 0; e < 4; e++) SetPadding(n, (NLEdge)e, v, NLPoint);
}

static Tree build(int cards) {
  Tree t = {0};
  t.all = malloc(sizeof(NLNodeRef) * (size_t)(cards * 6 + 2));
  t.root = Create(1);
  t.all[t.count++] = t.root;
  t.list = node(1, "list");
  t.all[t.count++] = t.list;
  if (!css) {
    SetFlexDirection(t.list, NLColumn);
    pad(t.list, 12);
    SetRowGap(t.list, 8, NLPoint);
  }
  Append(t.root, t.list);
  for (int i = 0; i < cards; i++) {
    NLNodeRef card = node(1, "card"), avatar = node(1, "avatar"), col = node(1, "col");
    NLNodeRef title = text("title", 3), subtitle = text("subtitle", 8);
    if (!css) {
      SetFlexDirection(card, NLRow);
      SetAlignItems(card, NLAlignCenter);
      pad(card, 12);
      SetColumnGap(card, 10, NLPoint);
      SetWidth(avatar, 40, NLPoint);
      SetHeight(avatar, 40, NLPoint);
      SetFlexShrink(avatar, 0);
      SetFlexDirection(col, NLColumn);
      SetFlexGrow(col, 1);
      SetFlexShrink(col, 1);
      SetRowGap(col, 2, NLPoint);
    }
    Append(col, title);
    Append(col, subtitle);
    Append(card, avatar);
    Append(card, col);
    t.all[t.count++] = card;
    t.all[t.count++] = avatar;
    t.all[t.count++] = col;
    t.all[t.count++] = title;
    t.all[t.count++] = subtitle;
    if (i % 3 == 0) {
      NLNodeRef badge = node(1, "badge");
      if (!css) {
        SetWidth(badge, 24, NLPoint);
        SetHeight(badge, 24, NLPoint);
        SetFlexShrink(badge, 0);
      }
      Append(card, badge);
      t.all[t.count++] = badge;
    }
    Append(t.list, card);
    if (i == 0) {
      t.firstAvatar = avatar;
      t.firstCard = card;
    }
  }
  return t;
}

static void destroy(Tree t) {
  for (int i = t.count - 1; i >= 0; i--) Destroy(t.all[i]);
  free(t.all);
}

static double now(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC_RAW, &ts);
  return ts.tv_sec * 1e3 + ts.tv_nsec / 1e6;
}

// The hooks of a host animator that plays nothing (NUC_ANIMATOR=1).
static double clockSeconds(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC_RAW, &ts);
  return (double)ts.tv_sec + (double)ts.tv_nsec / 1e9;
}
static void noMotion(void* owner, const uint8_t* records, size_t length) {
  (void)owner, (void)records, (void)length;
}
static void noSchedule(uint8_t mode, double delay) { (void)mode, (void)delay; }

static void layout(Tree t, float width) {
  Solve(t.root, width, HEIGHT);
  Apply(t.root);
}

static int cmp(const void* a, const void* b) {
  double x = *(const double*)a, y = *(const double*)b;
  return x < y ? -1 : x > y;
}

static double median(double* v, int n) {
  qsort(v, (size_t)n, sizeof(double), cmp);
  return v[n / 2];
}

#define SYM(var, name)                                   \
  do {                                                   \
    *(void**)&var = dlsym(h, name);                      \
    if (!var) {                                          \
      fprintf(stderr, "missing %s\n", name);             \
      return 1;                                          \
    }                                                    \
  } while (0)

int main(int argc, char** argv) {
  if (argc < 5) {
    fprintf(stderr, "usage: bench-native <provider.dylib> props|css <cards> <runs> [stylesheet.bin]\n");
    return 2;
  }
  void* h = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
  if (!h) {
    fprintf(stderr, "%s\n", dlerror());
    return 1;
  }
  css = strcmp(argv[2], "css") == 0;
  int cards = atoi(argv[3]), runs = atoi(argv[4]);
  SYM(Create, "NLCreate");
  SYM(Destroy, "NLDestroy");
  SYM(Append, "NLAppendChild");
  SYM(Solve, "NLSolve");
  SYM(Apply, "NLApplyLayout");
  SYM(SetWidth, "NLSetWidth");
  SYM(SetHeight, "NLSetHeight");
  SYM(SetFlexGrow, "NLSetFlexGrow");
  SYM(SetFlexShrink, "NLSetFlexShrink");
  SYM(SetFlexDirection, "NLSetFlexDirection");
  SYM(SetRowGap, "NLSetRowGap");
  SYM(SetColumnGap, "NLSetColumnGap");
  SYM(SetAlignItems, "NLSetAlignItems");
  SYM(SetPadding, "NLSetPadding");
  SYM(SetMeasure, "NLSetMeasureCallback");
  if (css) {
    SYM(SetStylesheet, "nuc_set_stylesheet");
    SYM(SetEnvironment, "nuc_set_environment");
    SYM(SetElement, "nuc_node_set_element");
    SYM(SetClassName, "nuc_node_set_class_name");
    FILE* f = fopen(argv[5], "rb");
    if (!f) return 1;
    fseek(f, 0, SEEK_END);
    long len = ftell(f);
    fseek(f, 0, SEEK_SET);
    uint8_t* bytes = malloc((size_t)len);
    if (fread(bytes, 1, (size_t)len, f) != (size_t)len) return 1;
    fclose(f);
    if (SetStylesheet(bytes, (size_t)len) != 0) return 1;
    SetEnvironment(WIDTH, HEIGHT, false, 1, 0, 0, 0, 0);
    // NUC_ANIMATOR=1: a host animator that does nothing, as an app has one registered. With it
    // the engine decides transitions for nodes whose rules declare them (docs/internals/MOTION.md).
    if (getenv("NUC_ANIMATOR")) {
      void (*SetAnimator)(double (*)(void), void (*)(void*, const uint8_t*, size_t), void (*)(uint8_t, double), void*);
      SYM(SetAnimator, "nuc_set_animator");
      SetAnimator(clockSeconds, noMotion, noSchedule, NULL);
    }
  }
  enum { BUILD, FIRST, UNCHANGED, LEAF, ROTATE, CLASS, THEME, N };
  const char* names[N] = {"build", "first layout", "unchanged", "one leaf size", "rotate", "class of one card",
                          "theme class on the list"};
  double* samples[N];
  for (int k = 0; k < N; k++) samples[k] = malloc(sizeof(double) * (size_t)runs);
  long firstMeasures = 0, rotateMeasures = 0;
  int nodes = 0;
  for (int r = 0; r < runs + 2; r++) {
    double t0 = now();
    Tree t = build(cards);
    double t1 = now();
    nodes = t.count;
    measures = 0;
    layout(t, WIDTH);
    double t2 = now();
    firstMeasures = measures;
    layout(t, WIDTH);
    double t3 = now();
    SetWidth(t.firstAvatar, r % 2 ? 44 : 48, NLPoint);
    layout(t, WIDTH);
    double t4 = now();
    measures = 0;
    layout(t, HEIGHT);
    double t5 = now();
    rotateMeasures = measures;
    layout(t, WIDTH);
    double cl = 0, th = 0;
    if (css) {
      double a = now();
      cls(t.firstCard, "card selected");
      layout(t, WIDTH);
      cl = now() - a;
      cls(t.firstCard, "card");
      layout(t, WIDTH);
      a = now();
      cls(t.list, "list roomy");
      layout(t, WIDTH);
      th = now() - a;
      cls(t.list, "list");
      layout(t, WIDTH);
    }
    destroy(t);
    if (r < 2) continue;  // warm-up
    int i = r - 2;
    samples[BUILD][i] = t1 - t0;
    samples[FIRST][i] = t2 - t1;
    samples[UNCHANGED][i] = t3 - t2;
    samples[LEAF][i] = t4 - t3;
    samples[ROTATE][i] = t5 - t4;
    samples[CLASS][i] = cl;
    samples[THEME][i] = th;
  }
  printf("{\"nodes\":%d", nodes);
  for (int k = 0; k < N; k++) {
    if (!css && (k == CLASS || k == THEME)) continue;
    printf(",\"%s\":%.4f", names[k], median(samples[k], runs));
  }
  printf(",\"measure calls (first)\":%ld,\"measure calls (rotate)\":%ld}\n", firstMeasures, rotateMeasures);
  return 0;
}
