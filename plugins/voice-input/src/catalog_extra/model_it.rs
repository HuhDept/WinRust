use super::super::{File, Member};

const MEMBERS: &[Member] = &[
    Member { path: "README", bytes: 349, sha256: "e383d360ea5a5d0730d3f70a2319ad8cdcd77e42254ed106c2570d774c2aac94" },
    Member { path: "am/final.mdl", bytes: 15955896, sha256: "4a4cd400c63a6636fc975f0aabc39e52d5f90c01c19415e38fed7b184f1cdbd1" },
    Member { path: "conf/mfcc.conf", bytes: 153, sha256: "463aa0c186e327380ad8e40f0fcb76e47cceddafc57f6d635bbce5589b43e23b" },
    Member { path: "conf/model.conf", bytes: 290, sha256: "8f14cb1eeb07c762c371db648c6be688d347236155ca0f64fb13b6567a8ce81f" },
    Member { path: "graph/Gr.fst", bytes: 33238113, sha256: "62196dba8cb959a5b0a25df58ff2d7e780536f9e6501ea74021d290ae670447a" },
    Member { path: "graph/HCLr.fst", bytes: 31961138, sha256: "e137c50d4ad835951a62f8a3fd8903d23ea74d3ddc42698c381a523e81ddb83e" },
    Member { path: "graph/disambig_tid.int", bytes: 125, sha256: "f0d36309d8b62b44e85f401058dfbf4bda3ef9791beec2d35e8c02fec7774f7e" },
    Member { path: "graph/phones/word_boundary.int", bytes: 1671, sha256: "191085a234a6635c021b6574321cd9927675f26c1b79be2cae2c9daa3b61b6e4" },
    Member { path: "ivector/final.dubm", bytes: 168048, sha256: "3bc07cd015044471d2375c596ecff980ab76fc3eecfcfc64789ff13e9fe7e790" },
    Member { path: "ivector/final.ie", bytes: 9927287, sha256: "fc2801f369143c3eef726badcb74b3a175d283471f5f7e068f11ed990017ff4a" },
    Member { path: "ivector/final.mat", bytes: 44975, sha256: "feeb7ace6ad6520abab617310a2de4cf05981017bb7b91d3684c40e88ec6c2c7" },
    Member { path: "ivector/global_cmvn.stats", bytes: 1070, sha256: "5dec656b8beb4baac08df8a71ded89917468c6927b49521c204359f19b2f2dcb" },
    Member { path: "ivector/online_cmvn.conf", bytes: 0, sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855" },
    Member { path: "ivector/splice.conf", bytes: 35, sha256: "9f0c5f7c82d18eaf25d8bce470efa9f7741f88411fe428774bc0a9bb69a24756" },
];
pub const FILE: File = File { name: "vosk-model-small-it-0.22", sha256: "9ec65e75861d1c6c2e457cccd932705340dcdf233f5b239f00733b4de0bf3267", bytes: 49665141, members: MEMBERS };
