use super::{File, Member, Model};

const MEMBERS_0: &[Member] = &[
    Member { path: "README", bytes: 660, sha256: "b662517cacda14945e159538d6dd8faff23bd706e024c4fb338b6013c9939b9e" },
    Member { path: "am/final.mdl", bytes: 15862383, sha256: "36d67b53dc90d96ea48097f9e17e7c5937689ad76cb8bed25091317bbaf25919" },
    Member { path: "conf/mfcc.conf", bytes: 131, sha256: "1e2228006d01d805ad1c267fee9f79709ca87ac51bd82b0e3f5c69ba543f0fc4" },
    Member { path: "conf/model.conf", bytes: 289, sha256: "dd7178da0e99fdbe489816c1e9702c3daa28e02accacc2993e0becb7af33b80c" },
    Member { path: "graph/Gr.fst", bytes: 32288259, sha256: "189b4f67c69eb34b9d8b47b12f184665e5445667ca5264579b61c6b9eb2cef1e" },
    Member { path: "graph/HCLr.fst", bytes: 32993810, sha256: "0b096f4676f306aa3e60d2244ef1e24c5c699b8794acf3c3946b59bcc9dca831" },
    Member { path: "graph/disambig_tid.int", bytes: 25, sha256: "c3af3dbc5eb301c4b282480d785c04b1642a8db83210a12332e9790e50146fd2" },
    Member { path: "graph/phones/word_boundary.int", bytes: 2166, sha256: "23081404fe1cc7338c013a4beec133637147d60472c06ab64ff88ee3d028a7b5" },
    Member { path: "ivector/final.dubm", bytes: 168048, sha256: "7dffe22bd992d7274fba925632bded4756d82dfd9b962d3c703110251fdf35b8" },
    Member { path: "ivector/final.ie", bytes: 9927287, sha256: "94f2558d00fe199ac01409281352eb16707ec075baaf9cc0d7b53011583cfa0e" },
    Member { path: "ivector/final.mat", bytes: 44975, sha256: "956577d396b636fe359b4321f10df5ed6a76bdfdec366b4a2b7d3242e524f04f" },
    Member { path: "ivector/global_cmvn.stats", bytes: 1077, sha256: "c600cbf4acfbfac99d587040d48dc31129cd635b112ff15bfa2e9d3b0cece1f8" },
    Member { path: "ivector/online_cmvn.conf", bytes: 95, sha256: "a2f3571754b64297cb7efb2e7ca3df61995c5a45fcbb97188f90613552bb2dfe" },
    Member { path: "ivector/splice.conf", bytes: 35, sha256: "9f0c5f7c82d18eaf25d8bce470efa9f7741f88411fe428774bc0a9bb69a24756" },
];
const FILE_0: File = File { name: "vosk-model-small-ru-0.22", sha256: "961d5ff98a17f4aa6de69864d0aa71fa5bac682301d2b5d17a3f24c5c99a46d4", bytes: 46236750, members: MEMBERS_0 };

const MEMBERS_1: &[Member] = &[
    Member { path: "README", bytes: 199, sha256: "c0cf286e4f7783306c5f6469b37db69228fb16803b03cae661edb2d7bba64ebb" },
    Member { path: "am/final.mdl", bytes: 15962575, sha256: "75370a0137f9daf8f469dedd7daa4513ae7a621f03240c6e512e2b50b656a7b6" },
    Member { path: "conf/mfcc.conf", bytes: 131, sha256: "1e2228006d01d805ad1c267fee9f79709ca87ac51bd82b0e3f5c69ba543f0fc4" },
    Member { path: "conf/model.conf", bytes: 290, sha256: "8f14cb1eeb07c762c371db648c6be688d347236155ca0f64fb13b6567a8ce81f" },
    Member { path: "graph/Gr.fst", bytes: 24013795, sha256: "023c8b7e30704a9e37765c635c252e608a02f361235bf94abdcf2a5225d85b20" },
    Member { path: "graph/HCLr.fst", bytes: 22416994, sha256: "5caafba3081e1646545ac6bff0dd7a318e53dcbdc86f237909ce1d2ac1293d34" },
    Member { path: "graph/disambig_tid.int", bytes: 102, sha256: "9ad87cc166d0998f08f758f47a6223a120dfffcbee805c4849c3aa5e6bb3c0fc" },
    Member { path: "graph/phones/word_boundary.int", bytes: 1761, sha256: "da199d9c991e0e84681ddbb34627b915b26302d50a8fdaa23c51e2bc3a50b5c3" },
    Member { path: "ivector/final.dubm", bytes: 168048, sha256: "8c5d7dd69d2122313baaf19f61f35dd3fa18b70c62ac0687e311e1c46e6daca7" },
    Member { path: "ivector/final.ie", bytes: 8288887, sha256: "3f37faf90c375b9e4740b569398b5829ed9cc07d19be6d441f72c3b71d7efcc6" },
    Member { path: "ivector/final.mat", bytes: 44975, sha256: "ddd83586dc5f928cda8738b922c85ffe38fc789cb5f9151a712ca12f37265382" },
    Member { path: "ivector/global_cmvn.stats", bytes: 1080, sha256: "33be09afcc80059847a275c3d043b51f1ab954c7c2438ddbbf4745e8ba144ff9" },
    Member { path: "ivector/online_cmvn.conf", bytes: 95, sha256: "a2f3571754b64297cb7efb2e7ca3df61995c5a45fcbb97188f90613552bb2dfe" },
    Member { path: "ivector/splice.conf", bytes: 35, sha256: "9f0c5f7c82d18eaf25d8bce470efa9f7741f88411fe428774bc0a9bb69a24756" },
];
const FILE_1: File = File { name: "vosk-model-small-en-us-0.15", sha256: "30f26242c4eb449f948e42cb302dd7a686cb29a3423a8367f99ff41780942498", bytes: 41205931, members: MEMBERS_1 };

const MEMBERS_2: &[Member] = &[
    Member { path: "libgcc_s_seh-1.dll", bytes: 606425, sha256: "201bf8a54ebb490f93ea4beb20740a483bf67036b90b5720f32d0c746a72d1e9" },
    Member { path: "libstdc++-6.dll", bytes: 26619146, sha256: "a1d96a848a567d7657e152cfe92e2fd62da412968cc11ec8bdb04bf20ebc5747" },
    Member { path: "libvosk.dll", bytes: 26447872, sha256: "9331c2f6a32cf77141af27c9750e79532718f51bbc2e3cea3c60f14ca4251e4e" },
    Member { path: "libvosk.lib", bytes: 16230308, sha256: "0b6786736e2325206be536a1182bc83791b51902fa8c05f6eb43a891532c6ed5" },
    Member { path: "libwinpthread-1.dll", bytes: 366907, sha256: "92caeb8a4ea281c674003462a233f3b445b685b0a6f93eb11254feda2dda9cde" },
    Member { path: "vosk_api.h", bytes: 12445, sha256: "4c96a346cb233c0dd2f9e84aa0d1e54bad05d738e14545f0f0227a1ee94f4261" },
];
const FILE_2: File = File { name: "vosk-win64-0.3.45", sha256: "f1dcc9cca460630f81ea8f71794f69c80bed6556d2a4e6237b5785e1d2dff34b", bytes: 14882445, members: MEMBERS_2 };

pub const RUNTIME: File = FILE_2;
pub const MODELS: &[Model] = &[
    Model { id: "ru", file: FILE_0, languages: "ru" },
    Model { id: "en", file: FILE_1, languages: "en" },
];
