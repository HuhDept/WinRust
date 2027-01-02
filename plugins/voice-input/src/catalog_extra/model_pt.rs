use super::super::{File, Member};

const MEMBERS: &[Member] = &[
    Member { path: "Gr.fst", bytes: 16007119, sha256: "d81023936f5557c06930802b1db4880f56d6ac51b16ed4e5060ceba06895442c" },
    Member { path: "HCLr.fst", bytes: 15510922, sha256: "8b45be1fa72913d61e37ac0b411177803848f4cda7728f74139b39acd1c0cf36" },
    Member { path: "README", bytes: 29, sha256: "85353085fa2096ef12cac654fa9534b186bef9b56a61f544da3ebfbd006b78bb" },
    Member { path: "disambig_tid.int", bytes: 54, sha256: "ca8970bc50b8ae2452749f75f5a12049e511075f9fc3f63acc1526c280a33748" },
    Member { path: "final.mdl", bytes: 13549849, sha256: "3e10e43ec01cf8d968bcc24c626a2eae2bfa77863bee82f36a554854afa1f147" },
    Member { path: "ivector/final.dubm", bytes: 168048, sha256: "28dcdc395b13a2085d20f7a2e850ef7e5216ba33ded76391b9690dd60f5143de" },
    Member { path: "ivector/final.ie", bytes: 8288887, sha256: "9345786636c358c9539591da71fb685ae82d8a96ce5de533fb8ac5fdafa965f0" },
    Member { path: "ivector/final.mat", bytes: 22575, sha256: "e310571390a3183718fce914bb022d297777c7ed860892a1812b576a698ec420" },
    Member { path: "ivector/global_cmvn.stats", bytes: 547, sha256: "8848c2dcf9919fbb3db574cbce59f980c3b11107c29adfa1fc42a4faed27e1a8" },
    Member { path: "ivector/online_cmvn.conf", bytes: 95, sha256: "a2f3571754b64297cb7efb2e7ca3df61995c5a45fcbb97188f90613552bb2dfe" },
    Member { path: "ivector/splice.conf", bytes: 35, sha256: "9f0c5f7c82d18eaf25d8bce470efa9f7741f88411fe428774bc0a9bb69a24756" },
    Member { path: "mfcc.conf", bytes: 153, sha256: "d3d4c517da7e6d02ed85803eebf77bca3f7f48c9ab6dc035013250b36187f274" },
    Member { path: "phones.txt", bytes: 1923, sha256: "dc207b906747b59e9e3da0af30e8f8d6712c9897ad7df06929d4b2cae7ee13f1" },
    Member { path: "word_boundary.int", bytes: 2481, sha256: "b8f981d84d8765fb15003ac54ec0f9599efa65a00d6d4d60086e5969ad45ff01" },
];
pub const FILE: File = File { name: "vosk-model-small-pt-0.3", sha256: "6e1ce909032e1afa7a88e68a3d628ecafff302bdf195befab308826c395e93b7", bytes: 32453112, members: MEMBERS };
