const verbs = {
  save(state, {values}) {
    if (!Array.isArray(values) || values.length !== 2 ||
        ![state.quantity,state.rate].every((field,i) =>
          Number.isInteger(values[i]) && values[i] >= 0 && values[i] <= field.max))
      throw Error("Values must stay within the slider limits.");
    state.values = values;
  }
};
