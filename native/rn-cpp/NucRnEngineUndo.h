#pragma once

#include <cstdint>
#include <memory>
#include <utility>
#include <vector>

namespace nucss::rnlite {

enum class EngineUndoKind : uint8_t {
  RemoveInsertedNode,
  RestoreUpsertedNode,
  RestoreChildren,
  RestoreRemovedNode,
  RestoreStateBits,
  RestoreInlineLayout,
};

// One engine mutation made by a commit that has not won yet, recorded so the commit can be rolled
// back. Only the kinds that restore a node keep a snapshot of its committed state; the snapshot is
// taken when the commit runs and never re-read from the committed nodes, which a competing commit
// may finalize before this one rolls back.
//
// Free of Fabric types so the rollback order is unit-tested standalone.
template <typename TagT, typename StateT, typename TagListT>
struct EngineUndoOpT {
  EngineUndoKind kind{EngineUndoKind::RemoveInsertedNode};
  TagT tag{};
  uint32_t prevStateBits{0};
  // RestoreChildren, RestoreRemovedNode.
  TagListT prevChildren{};
  // RestoreUpsertedNode, RestoreRemovedNode, RestoreInlineLayout.
  std::unique_ptr<const StateT> prevState;

  static EngineUndoOpT removeInserted(TagT tag) {
    EngineUndoOpT op;
    op.kind = EngineUndoKind::RemoveInsertedNode;
    op.tag = tag;
    return op;
  }

  static EngineUndoOpT restoreUpserted(TagT tag, const StateT& prev) {
    EngineUndoOpT op;
    op.kind = EngineUndoKind::RestoreUpsertedNode;
    op.tag = tag;
    op.prevState = std::make_unique<const StateT>(prev);
    return op;
  }

  static EngineUndoOpT restoreChildren(TagT tag, TagListT prevChildren) {
    EngineUndoOpT op;
    op.kind = EngineUndoKind::RestoreChildren;
    op.tag = tag;
    op.prevChildren = std::move(prevChildren);
    return op;
  }

  static EngineUndoOpT restoreRemoved(TagT tag, const StateT& prev, TagListT prevChildren, uint32_t stateBits) {
    EngineUndoOpT op;
    op.kind = EngineUndoKind::RestoreRemovedNode;
    op.tag = tag;
    op.prevState = std::make_unique<const StateT>(prev);
    op.prevChildren = std::move(prevChildren);
    op.prevStateBits = stateBits;
    return op;
  }

  static EngineUndoOpT restoreStateBits(TagT tag, uint32_t jsxBits) {
    EngineUndoOpT op;
    op.kind = EngineUndoKind::RestoreStateBits;
    op.tag = tag;
    op.prevStateBits = jsxBits;
    return op;
  }

  static EngineUndoOpT restoreInlineLayout(TagT tag, const StateT& prev) {
    EngineUndoOpT op;
    op.kind = EngineUndoKind::RestoreInlineLayout;
    op.tag = tag;
    op.prevState = std::make_unique<const StateT>(prev);
    return op;
  }
};

// Undoes `ops` newest first through `engine`, which provides `removeNode(tag)`,
// `upsertNode(tag, state)`, `restoreRemovedStateBits(tag, bits)`, `restoreJsxStateBits(tag, bits)`,
// `restoreInlineLayout(tag, state)` and `setChildren(tag, children)`. Child lists are restored last,
// once every removed node is back: the engine drops children it does not know.
template <typename Op, typename Engine>
void rollbackEngineUndoOps(const std::vector<Op>& ops, Engine& engine) {
  std::vector<const Op*> childrenRestoreOps;
  for (auto it = ops.rbegin(); it != ops.rend(); ++it) {
    const Op& op = *it;
    switch (op.kind) {
      case EngineUndoKind::RemoveInsertedNode:
        engine.removeNode(op.tag);
        break;
      case EngineUndoKind::RestoreUpsertedNode:
        if (op.prevState) {
          engine.upsertNode(op.tag, *op.prevState);
        }
        break;
      case EngineUndoKind::RestoreChildren:
        childrenRestoreOps.push_back(&op);
        break;
      case EngineUndoKind::RestoreRemovedNode:
        if (op.prevState) {
          engine.upsertNode(op.tag, *op.prevState);
        }
        if (op.prevStateBits != 0) {
          engine.restoreRemovedStateBits(op.tag, op.prevStateBits);
        }
        childrenRestoreOps.push_back(&op);
        break;
      case EngineUndoKind::RestoreStateBits:
        engine.restoreJsxStateBits(op.tag, op.prevStateBits);
        break;
      case EngineUndoKind::RestoreInlineLayout:
        if (op.prevState) {
          engine.restoreInlineLayout(op.tag, *op.prevState);
        }
        break;
    }
  }
  for (const Op* op : childrenRestoreOps) {
    engine.setChildren(op->tag, op->prevChildren);
  }
}

} // namespace nucss::rnlite
