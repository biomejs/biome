class Board {
  @OneToMany((type) => Topic, (topic) => topic.board)
  topics: Topic[];

  @OneToMany((type) => Topic, (topic) => topic.boardWithAVeryLongNameThatDoesNotFitOnTheLine)
  longTopics: Topic[];
}

// Outside a decorator, several function arguments break
oneToMany((type) => Topic, (topic) => topic.board);
