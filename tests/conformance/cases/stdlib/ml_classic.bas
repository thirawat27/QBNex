' ml: scikit-learn style models, splits and scores.
$CONSOLE:ONLY
'$IMPORT:'ml'
DEFLNG A-Z
Tensor_Device "cpu"
Tensor_Seed 5

' metrics on fixed labels
yt = Tensor_From("[0, 0, 1, 1, 2, 2]")
yp = Tensor_From("[0, 1, 1, 1, 2, 0]")
PRINT USING "acc #.### precision #.### recall #.### f1 #.###"; ML_Accuracy#(yt, yp); ML_Metric#("precision", yt, yp); ML_Metric#("recall", yt, yp); ML_Metric#("f1", yt, yp)
Tensor_Print ML_Confusion(yt, yp)
PRINT USING "mse #.### mae #.### r2 #.###"; ML_Metric#("mse", Tensor_From("[1, 2, 3]"), Tensor_From("[1, 2, 4]")); ML_Metric#("mae", Tensor_From("[1, 2, 3]"), Tensor_From("[1, 2, 4]")); ML_Metric#("r2", Tensor_From("[1, 2, 3]"), Tensor_From("[1, 2, 4]"))
PRINT USING "auc #.###"; ML_Metric#("roc_auc", Tensor_From("[0, 0, 1, 1]"), Tensor_From("[0.1, 0.4, 0.35, 0.8]"))

' linear regression finds y = 3 a - 2 b + 1 exactly
x = Tensor_Randn("50, 2")
y = Tensor_AddS(Tensor_Sub(Tensor_MulS(Tensor_Column(x, 0), 3), Tensor_MulS(Tensor_Column(x, 1), 2)), 1)
lin = ML_LinearRegression(x, y)
c = ML_Param(lin, "coef")
PRINT USING "coef ##.### ##.### intercept ##.###"; Tensor_At#(c, 0); Tensor_At#(c, 1); Tensor_Item#(ML_Param(lin, "intercept"))
PRINT USING "r2 #.###"; ML_Score#(lin, x, y)
PRINT ML_Info$(lin)

' two clouds of points
a = Tensor_AddS(Tensor_MulS(Tensor_Randn("40, 2"), 0.5), 2)
b = Tensor_AddS(Tensor_MulS(Tensor_Randn("40, 2"), 0.5), -2)
pts = Tensor_Concat(Tensor_List$(a, b))
lab = Tensor_Concat(Tensor_List$(Tensor_Zeros("40"), Tensor_Ones("40")))
ML_Split pts, lab, 0.25, xTr, xTe, yTr, yTe
PRINT Tensor_Shape$(xTr); " "; Tensor_Shape$(xTe); " "; Tensor_Shape$(yTr); " "; Tensor_Shape$(yTe)
PRINT "logistic"; ML_Score#(ML_Logistic(xTr, yTr), xTe, yTe)
PRINT "knn"; ML_Score#(ML_KNN(xTr, yTr, 3), xTe, yTe)
PRINT "bayes"; ML_Score#(ML_NaiveBayes(xTr, yTr), xTe, yTe)
PRINT "tree"; ML_Score#(ML_DecisionTree(xTr, yTr, 3), xTe, yTe)
forest = ML_RandomForest(xTr, yTr, 20)
PRINT "forest"; ML_Score#(forest, xTe, yTe)
PRINT Tensor_Shape$(ML_PredictProba(forest, xTe))
PRINT "cv"; ML_CrossVal#("knn", pts, lab, 4, 3)

' k-means finds the two centers (sorted by x)
km = ML_KMeans(pts, 2)
cen = ML_Param(km, "centroids")
IF Tensor_Get#(cen, "0, 0") > Tensor_Get#(cen, "1, 0") THEN lo = 1 ELSE lo = 0
PRINT USING "centers near ## and ##"; CINT(Tensor_Get#(cen, STR$(lo) + ", 0")); CINT(Tensor_Get#(cen, STR$(1 - lo) + ", 0"))

' scalers and PCA
s = ML_StandardScaler(pts)
z = ML_Transform(s, pts)
PRINT USING "scaled mean #.### std #.###"; ABS(Tensor_Average#(z)); Tensor_Item#(Tensor_Std(Tensor_Column(z, 0)))
back = ML_InverseTransform(s, z)
PRINT "inverse ok:"; Tensor_Item#(Tensor_Max(Tensor_Abs(Tensor_Sub(back, pts)))) < 0.0001
mm = ML_MinMaxScaler(pts)
PRINT Tensor_Item#(Tensor_Min(ML_Transform(mm, pts))); Tensor_Item#(Tensor_Max(ML_Transform(mm, pts)))
line3 = Tensor_MatMul(Tensor_Randn("30, 1"), Tensor_From("[[1, 2, 3]]"))
pca = ML_PCA(line3, 2)
PRINT USING "first component explains #.###"; Tensor_At#(ML_Param(pca, "explained_variance_ratio"), 0)
PRINT Tensor_Shape$(ML_Transform(pca, line3))
