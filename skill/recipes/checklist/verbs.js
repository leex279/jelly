const verbs = {
  toggle(state, {id, index, expected}, {by, at_ms}) {
    const task = id == null && Number.isInteger(index)
      ? state.tasks[index] : state.tasks.find(item => item.id === id);
    if (!task) throw Error("Choose an existing task.");
    if (expected !== undefined && expected !== !!task.done)
      throw Error("This task just changed. Check its current status.");
    task.done = task.done ? null : {by, at_ms};
  }
};
