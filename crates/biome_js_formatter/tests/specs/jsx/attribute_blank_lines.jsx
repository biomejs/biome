const blankLine = <Component first={1}

  second={2} />;

const blankLines = <Component first={1}


  second={2} third="3" />;

const spread = <Component first={1}

  {...props}

  second={2}>child</Component>;

const comment = <Component first={1} // first

  // second
  second={2} />;

const none = <Component first={1} second={2} />;
