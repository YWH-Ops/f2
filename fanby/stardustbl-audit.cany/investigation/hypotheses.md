# Hypotheses

## hyp_1 (Supported)

danji100 这个包是原版直接转发，包内没有任何被替换的条目

Prediction: 若成立：全部条目 CRC 正常、无嵌套可疑归档、无新增类名

Supporting: ev_595f4c4e958e12452e80544b6330fa054968e9f91ecce57677fa56b371ba7ca8, ev_d2133904b94c44f727552383cfae192753810959c4f8407b43cb323fb5f3f269, ev_dc0cf57f5cfe5d980098816b14ee4166323b7ba8dcc010435c390764d39d38dc

- 2213 个非 META-INF 条目的 SHA1 摘要与 MANIFEST.MF 逐条一致（0 处不符），SF 的 SHA1-Digest-Manifest = SHA1(MANIFEST.MF)，CERT.RSA 用证书公钥对 CERT.SF 验签成功（SHA-1/RSA-2048）。571 个 .jsc 全部在签名清单内。中央目录后 0 追加字节、无嵌套容器被解开、无新增条目。所以包内没有任何条目在签名后被替换。
## hyp_2 (Refuted)

破解改动落在 Java/DEX 层的支付与授权校验上

Prediction: 若成立：classes.dex 里会出现非官方 SDK 命名的类，或 Google Play 计费调用被替换成恒成功返回

Contradicting: ev_b2e8dc93d6a0e5f9319f60095f67041b49f30bf7091eecde79a532a3a5fe6ac7, ev_84d4391725d75b0f80ad4934286178f4acede8420f399fa862ef4aab702a013d

- classes.dex 7932 个类全部落在已知引擎与 SDK 命名空间（cocos2dx、google、tencent、facebook、appsflyer、billingclient 等），未见任何非官方命名或注入的包；支付相关类只有官方 BillingManager/BillingConstants 与 Google Play 计费接口，没有替换成恒成功桩。
## hyp_3 (Supported)

破解改动落在脚本资源层（.jsc 与 json），DEX 未动

Prediction: 若成立：DEX 类名全是官方引擎与 SDK 命名，改动只体现在 assets 内容上

Supporting: ev_0fcf8ccfa9dde66580d1a22c16ea1b8049ae2f6471bdeffb2b61bc9419ca8141, ev_d60b10efa307c43212c47093c87fef700fd4ef373c7b6ed5783355628036d60e, ev_0d11c2c702df46857eea777f49ef7121054bb624a7be8efb39746c1d7b549b8a, ev_4db7549c9943586aae47591b37b9de8cd00352e4b45f512e6fd1830b87199b45, ev_6d291cf23027c2be96e9d964a8a5cb18b349d90ab25cb83bc6ef89a643ca7202, ev_060ab8e5b295db8008b8e8e287f00d8ae7916fb4e969d834a60d771600ea6164, ev_f35aca82b16b55c8345a3eb2285313fe7c7a1e44aef4b93c51722818471cc93c, ev_d2133904b94c44f727552383cfae192753810959c4f8407b43cb323fb5f3f269

- 单机能力确实落在脚本层：常量脚本里成对存在 LOGIN_HTTP_URL / LOGIN_HTTP_URL_LOCAL、PAYMENT_HTTP_URL / PAYMENT_HTTP_URL_LOCAL，本地端点是 http://47.92.86.109:8800/webserver/index.php 与 :8080/paymentServer，另有 LOCAL_BUILD、ENABLE_DEBUG_LOGIN、ENABLE_GM、CHECH_UPDATE。但要紧的限定：这些 .jsc 的摘要在 v1 清单里逐条匹配，所以它们是签名之前就已在构建产物里，不是发布站打包时改的。
## hyp_4 (Testing)

danji100 这个包要么是开发方自己的内部/离线构建被直接外传，要么是掌握原签名私钥的人在签名前构建的改版；发布站只做了转发与改名

Prediction: 若成立：包内不应出现发布站自己的标识、联系方式或额外条目，且所有条目摘要都归属于 CN=lijiejun,OU=pinotnoir 这次签名；若被人用别的私钥重签，证书主体应变成那个人或站点

- 解包后的 270 布局与 571 .jsc 里没有发布站标识、也没有被替换的资源；但缺官方同版本包做逐条目对照，结论仍停在 testing。
