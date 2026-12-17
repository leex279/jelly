const verbs = {
  bookmark(state, {index}, {by}) {
    if (!Number.isInteger(index) || !state.topics[index]) throw Error("Choose a topic.");
    state.bookmarks ??= {};
    state.bookmarks["by:" + by] = index;
  }
};
