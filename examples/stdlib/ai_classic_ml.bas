' Classic machine learning, scikit-learn style: a made-up table of customers
' (age, income, visits per month, minutes per visit) and whether they bought.
' Scales the columns, compares models with cross validation, scores the
' best one on held-out rows, then looks at the data with PCA and k-means.
$CONSOLE:ONLY
'$IMPORT:'ml'
DEFLNG A-Z

CONST CUSTOMERS = 300
Tensor_Seed 7
RANDOMIZE 7
DIM rows(0 TO CUSTOMERS * 4 - 1) AS SINGLE, bought(0 TO CUSTOMERS - 1) AS SINGLE
FOR i = 0 TO CUSTOMERS - 1
    age! = 18 + RND * 50
    income! = 15 + RND * 85
    visits! = RND * 12
    minutes! = 1 + RND * 30
    rows(i * 4) = age!: rows(i * 4 + 1) = income!: rows(i * 4 + 2) = visits!: rows(i * 4 + 3) = minutes!
    score! = income! / 40 + visits! / 4 + minutes! / 15 - ABS(age! - 40) / 20 + (RND - 0.5) * 1.2
    IF score! > 2.6 THEN bought(i) = 1
NEXT
x = Tensor_FromSingles(rows(), STR$(CUSTOMERS) + ", 4")
y = Tensor_FromSingles(bought())
PRINT USING "### customers, ###.#% bought"; CUSTOMERS; Tensor_Average#(y) * 100

scaler = ML_StandardScaler(x)
xs = ML_Transform(scaler, x)

PRINT
PRINT "5-fold cross validation accuracy:"
PRINT USING "  logistic regression  #.###"; ML_CrossVal#("logistic", xs, y, 5, 0.1, 300)
PRINT USING "  k nearest (k = 7)    #.###"; ML_CrossVal#("knn", xs, y, 5, 7, 1)
PRINT USING "  naive Bayes          #.###"; ML_CrossVal#("naive_bayes", xs, y, 5)
PRINT USING "  decision tree        #.###"; ML_CrossVal#("tree", xs, y, 5, 5, 2, 1)
PRINT USING "  random forest        #.###"; ML_CrossVal#("forest", xs, y, 5, 60, 0, 0, 1)

ML_Split xs, y, 0.25, xTr, xTe, yTr, yTe
forest = ML_RandomForest(xTr, yTr, 100)
pred = ML_Predict(forest, xTe)
PRINT
PRINT "random forest on the held-out quarter:"
PRINT USING "  accuracy #.###  precision #.###  recall #.###  f1 #.###"; ML_Accuracy#(yTe, pred); ML_Metric#("precision", yTe, pred); ML_Metric#("recall", yTe, pred); ML_Metric#("f1", yTe, pred)
PRINT USING "  ROC AUC  #.###"; ML_Metric#("roc_auc", yTe, Tensor_Column(ML_PredictProba(forest, xTe), 1))
PRINT "  confusion (rows true, columns predicted):"
Tensor_Print ML_Confusion(yTe, pred)
importance = ML_Param(forest, "feature_importances")
cols$ = "age     income  visits  minutes "
PRINT "  feature importance:"
FOR j = 0 TO 3
    PRINT USING "    \      \ #.###  "; MID$(cols$, j * 8 + 1, 8); Tensor_At#(importance, j);
    PRINT STRING$(INT(Tensor_At#(importance, j) * 40), "#")
NEXT

pca = ML_PCA(xs, 2)
ratio = ML_Param(pca, "explained_variance_ratio")
PRINT
PRINT USING "PCA: two components keep ###.#% of the variance"; (Tensor_At#(ratio, 0) + Tensor_At#(ratio, 1)) * 100
km = ML_KMeans(xs, 3)
groups = ML_Predict(km, xs)
FOR g = 0 TO 2
    members = Tensor_CompareS(groups, "=", g)
    count# = Tensor_Total#(members)
    PRINT USING "  group #: ### customers, ###.#% bought"; g; count#; Tensor_Total#(Tensor_Mul(members, y)) / count# * 100
NEXT
